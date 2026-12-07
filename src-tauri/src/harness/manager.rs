// SPDX-License-Identifier: AGPL-3.0-only
//! Process manager for in-app agent turns (BUILD §6):
//! - concurrency cap of 4 active turns with FIFO waiting queue;
//! - Windows Job Object isolation per turn so cancel/quit kills entire subprocess trees;
//! - automatic per-session Beryl MCP bearer token injection;
//! - real-time `agent-turn-event` streaming to the main window.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use rand::Rng as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Notify, Semaphore};

use super::adapters::{self, McpInjection, ParsedEvent, StreamMode};
use super::job::ProcessJob;
use crate::agents;
use crate::mcp::Mcp;

pub const MAX_CONCURRENT: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentTurnRequest {
    pub agent_id: String,
    pub model_id: Option<String>,
    /// The reasoning effort chosen in the picker; none for the model's default.
    pub effort: Option<String>,
    pub prompt: String,
    pub project_dir: Option<String>,
    pub resume_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentTurnAck {
    pub turn_id: String,
    pub queued: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentManagerStatus {
    pub running: u32,
    pub queued: u32,
    pub max_concurrent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum AgentTurnEvent {
    Started {
        turn_id: String,
        agent_id: String,
        model_id: Option<String>,
    },
    SessionId {
        turn_id: String,
        session_id: String,
    },
    Status {
        turn_id: String,
        text: String,
    },
    TextDelta {
        turn_id: String,
        text: String,
    },
    ThoughtDelta {
        turn_id: String,
        text: String,
    },
    ToolUse {
        turn_id: String,
        id: String,
        name: String,
        summary: String,
    },
    ToolResult {
        turn_id: String,
        id: String,
        ok: bool,
        summary: String,
    },
    Done {
        turn_id: String,
        status: String,
        error: Option<String>,
    },
}

struct TurnHandle {
    cancel: Arc<Notify>,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    job: Mutex<Option<Arc<ProcessJob>>>,
}

impl TurnHandle {
    fn new() -> Self {
        Self {
            cancel: Arc::new(Notify::new()),
            cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            job: Mutex::new(None),
        }
    }

    fn cancel(&self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.cancel.notify_waiters();
        if let Some(job) = self.job.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            job.terminate();
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::SeqCst)
    }
}

pub struct AgentManager {
    permits: Arc<Semaphore>,
    turns: Mutex<HashMap<String, Arc<TurnHandle>>>,
    running: std::sync::atomic::AtomicU32,
    queued: std::sync::atomic::AtomicU32,
}

impl Default for AgentManager {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentManager {
    pub fn new() -> Self {
        Self {
            permits: Arc::new(Semaphore::new(MAX_CONCURRENT)),
            turns: Mutex::new(HashMap::new()),
            running: std::sync::atomic::AtomicU32::new(0),
            queued: std::sync::atomic::AtomicU32::new(0),
        }
    }

    pub fn status(&self) -> AgentManagerStatus {
        AgentManagerStatus {
            running: self.running.load(std::sync::atomic::Ordering::Acquire),
            queued: self.queued.load(std::sync::atomic::Ordering::Acquire),
            max_concurrent: MAX_CONCURRENT as u32,
        }
    }

    pub fn cancel(&self, turn_id: &str) -> bool {
        let handle = self
            .turns
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(turn_id)
            .cloned();
        if let Some(h) = handle {
            h.cancel();
            true
        } else {
            false
        }
    }

    pub fn start_turn(
        self: &Arc<Self>,
        app: AppHandle,
        req: AgentTurnRequest,
    ) -> Result<AgentTurnAck, String> {
        let prompt = req.prompt.trim().to_owned();
        if prompt.is_empty() {
            return Err("message is empty".into());
        }
        let detected = agents::detect();
        let Some(agent) = detected.into_iter().find(|a| a.id == req.agent_id) else {
            return Err(format!("unknown agent \"{}\"", req.agent_id));
        };
        let Some(exe_path) = agent.path else {
            return Err(format!("{} is not installed on PATH", agent.name));
        };

        let bytes: [u8; 6] = rand::rng().random();
        let turn_id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let handle = Arc::new(TurnHandle::new());
        self.turns
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(turn_id.clone(), handle.clone());

        let queued = self.permits.available_permits() == 0;
        if queued {
            self.queued
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        }

        let mgr = self.clone();
        let tid = turn_id.clone();
        tauri::async_runtime::spawn(async move {
            mgr.run_turn(app, tid, req, exe_path, handle, queued).await;
        });

        Ok(AgentTurnAck { turn_id, queued })
    }

    async fn run_turn(
        self: Arc<Self>,
        app: AppHandle,
        turn_id: String,
        req: AgentTurnRequest,
        exe_path: String,
        handle: Arc<TurnHandle>,
        was_queued: bool,
    ) {
        let emit = |ev: AgentTurnEvent| {
            let _ = app.emit_to("main", "agent-turn-event", ev);
        };

        if was_queued {
            emit(AgentTurnEvent::Status {
                turn_id: turn_id.clone(),
                text: "Waiting for an open agent slot…".into(),
            });
        }

        let permit = tokio::select! {
            p = self.permits.clone().acquire_owned() => p.ok(),
            _ = handle.cancel.notified() => None,
        };
        if was_queued {
            self.queued
                .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
        }
        let Some(_permit) = permit else {
            self.finish_turn(&turn_id, &emit, "cancelled", None);
            return;
        };
        if handle.is_cancelled() {
            self.finish_turn(&turn_id, &emit, "cancelled", None);
            return;
        }

        self.running
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        emit(AgentTurnEvent::Started {
            turn_id: turn_id.clone(),
            agent_id: req.agent_id.clone(),
            model_id: req.model_id.clone(),
        });

        let mcp_inj = {
            let mcp = app.state::<Arc<Mcp>>();
            let client_name = format!("{}-{}", req.agent_id, &turn_id[..6]);
            match (mcp.url(), mcp.token_for(&client_name)) {
                (Some(url), Ok(bearer_token)) => Some(McpInjection {
                    url,
                    bearer_token,
                    client_name,
                }),
                _ => None,
            }
        };

        let cwd = req
            .project_dir
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        let spec = match adapters::build_launch(
            &req.agent_id,
            &exe_path,
            req.model_id.as_deref(),
            req.effort.as_deref(),
            &req.prompt,
            req.resume_id.as_deref(),
            mcp_inj.as_ref(),
        ) {
            Ok(s) => s,
            Err(e) => {
                self.running
                    .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                self.finish_turn(&turn_id, &emit, "failed", Some(e));
                return;
            }
        };

        let result = if spec.mode == StreamMode::AcpRpc {
            run_acp_turn(&spec, &cwd, mcp_inj.as_ref(), &turn_id, &handle, &emit).await
        } else {
            run_direct_turn(&spec, &cwd, &turn_id, &handle, &emit).await
        };

        for tmp in &spec.temp_files {
            let _ = std::fs::remove_file(tmp);
        }

        self.running
            .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
        match result {
            Ok(()) if handle.is_cancelled() => self.finish_turn(&turn_id, &emit, "cancelled", None),
            Ok(()) => self.finish_turn(&turn_id, &emit, "completed", None),
            Err(_) if handle.is_cancelled() => self.finish_turn(&turn_id, &emit, "cancelled", None),
            Err(err) => self.finish_turn(&turn_id, &emit, "failed", Some(err)),
        }
    }

    fn finish_turn(
        &self,
        turn_id: &str,
        emit: &impl Fn(AgentTurnEvent),
        status: &str,
        error: Option<String>,
    ) {
        self.turns
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(turn_id);
        emit(AgentTurnEvent::Done {
            turn_id: turn_id.to_owned(),
            status: status.to_owned(),
            error,
        });
    }
}

async fn run_direct_turn(
    spec: &adapters::LaunchSpec,
    cwd: &std::path::Path,
    turn_id: &str,
    handle: &Arc<TurnHandle>,
    emit: &impl Fn(AgentTurnEvent),
) -> Result<(), String> {
    let mut cmd = adapters::configure_command(spec, cwd)?;
    cmd.stdin(if spec.stdin_prompt.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start {}: {e}", spec.program))?;
    attach_job(&child, handle);

    if let (Some(prompt), Some(mut stdin)) = (spec.stdin_prompt.as_deref(), child.stdin.take()) {
        let _ = stdin.write_all(prompt.as_bytes()).await;
        let _ = stdin.write_all(b"\n").await;
        let _ = stdin.shutdown().await;
    }

    let stderr_tail = Arc::new(Mutex::new(VecDeque::<String>::with_capacity(8)));
    if let Some(stderr) = child.stderr.take() {
        let tail = stderr_tail.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let mut g = tail.lock().unwrap_or_else(|e| e.into_inner());
                if g.len() >= 8 {
                    g.pop_front();
                }
                g.push_back(line);
            }
        });
    }

    let mut saw_error: Option<String> = None;
    let mut saw_text = false;
    if let Some(stdout) = child.stdout.take() {
        let mut lines = BufReader::new(stdout).lines();
        loop {
            tokio::select! {
                _ = handle.cancel.notified() => {
                    let _ = child.kill().await;
                    return Ok(());
                }
                next = lines.next_line() => {
                    match next {
                        Ok(Some(line)) => {
                            for ev in adapters::parse_line(spec.mode, &line) {
                                dispatch_parsed(turn_id, ev, emit, &mut saw_text, &mut saw_error);
                            }
                        }
                        Ok(None) | Err(_) => break,
                    }
                }
            }
        }
    }

    let status = child.wait().await.map_err(|e| format!("wait child: {e}"))?;
    if let Some(err) = saw_error {
        return Err(adapters::redact_secrets(&err));
    }
    if !status.success() {
        let tail = stderr_tail
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        let clean = adapters::redact_secrets(tail.trim());
        return Err(if clean.is_empty() {
            format!("agent exited with status {status}")
        } else {
            clean
        });
    }
    if !saw_text {
        emit(AgentTurnEvent::Status {
            turn_id: turn_id.to_owned(),
            text: "Turn finished.".into(),
        });
    }
    Ok(())
}

/// Runs a single ACP turn (used for Antigravity CLI `agy acp`) with live `mcpServers` injection.
async fn run_acp_turn(
    spec: &adapters::LaunchSpec,
    cwd: &std::path::Path,
    mcp: Option<&McpInjection>,
    turn_id: &str,
    handle: &Arc<TurnHandle>,
    emit: &impl Fn(AgentTurnEvent),
) -> Result<(), String> {
    let mut cmd = adapters::configure_command(spec, cwd)?;
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start ACP agent: {e}"))?;
    attach_job(&child, handle);

    let mut stdin = child.stdin.take().ok_or("ACP stdin unavailable")?;
    let mut lines = BufReader::new(child.stdout.take().ok_or("ACP stdout unavailable")?).lines();

    // 1. initialize
    send_rpc(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": 1, "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false }, "clientInfo": { "name": "beryl", "version": "0.1.0" } }
        }),
    )
    .await?;
    let init_resp = read_rpc_response(&mut lines, &mut stdin, 1, turn_id, handle, emit).await?;
    if let Some(err) = rpc_error(&init_resp) {
        let _ = child.kill().await;
        return Err(err);
    }

    // 2. session/new with Beryl MCP injected
    let mcp_servers = match mcp {
        Some(m) => json!([{
            "type": "http",
            "name": "beryl",
            "url": m.url,
            "headers": [{ "name": "Authorization", "value": format!("Bearer {}", m.bearer_token) }]
        }]),
        None => json!([]),
    };
    send_rpc(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": { "cwd": cwd.display().to_string(), "mcpServers": mcp_servers }
        }),
    )
    .await?;
    let sess_resp = read_rpc_response(&mut lines, &mut stdin, 2, turn_id, handle, emit).await?;
    if let Some(err) = rpc_error(&sess_resp) {
        let _ = child.kill().await;
        return Err(err);
    }
    let session_id = sess_resp
        .pointer("/result/sessionId")
        .and_then(Value::as_str)
        .ok_or("ACP session/new returned no sessionId")?
        .to_owned();
    emit(AgentTurnEvent::SessionId {
        turn_id: turn_id.to_owned(),
        session_id: session_id.clone(),
    });

    // The chosen model and effort, as session options. An agent that refuses one keeps its default.
    for (i, (config_id, value)) in spec.acp_config.iter().enumerate() {
        let id = 10 + i as i64;
        send_rpc(
            &mut stdin,
            json!({
                "jsonrpc": "2.0", "id": id, "method": "session/set_config_option",
                "params": { "sessionId": session_id, "configId": config_id, "value": value }
            }),
        )
        .await?;
        let _ = read_rpc_response(&mut lines, &mut stdin, id, turn_id, handle, emit).await?;
    }

    // 3. session/prompt
    let prompt_text = spec.stdin_prompt.as_deref().unwrap_or("");
    send_rpc(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": { "sessionId": session_id, "prompt": [{ "type": "text", "text": prompt_text }] }
        }),
    )
    .await?;
    let prompt_resp = read_rpc_response(&mut lines, &mut stdin, 3, turn_id, handle, emit).await?;
    let _ = child.kill().await;
    if let Some(err) = rpc_error(&prompt_resp) {
        return Err(err);
    }
    Ok(())
}

async fn send_rpc(stdin: &mut tokio::process::ChildStdin, msg: Value) -> Result<(), String> {
    let mut s = msg.to_string();
    s.push('\n');
    stdin
        .write_all(s.as_bytes())
        .await
        .map_err(|e| format!("ACP write: {e}"))?;
    stdin.flush().await.map_err(|e| format!("ACP flush: {e}"))
}

async fn read_rpc_response(
    lines: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    stdin: &mut tokio::process::ChildStdin,
    expect_id: i64,
    turn_id: &str,
    handle: &Arc<TurnHandle>,
    emit: &impl Fn(AgentTurnEvent),
) -> Result<Value, String> {
    let mut saw_text = false;
    let mut saw_error = None;
    loop {
        tokio::select! {
            _ = handle.cancel.notified() => return Err("cancelled".into()),
            next = lines.next_line() => {
                let line = match next {
                    Ok(Some(l)) => l,
                    Ok(None) => return Err("ACP process closed before responding".into()),
                    Err(e) => return Err(format!("ACP read: {e}")),
                };
                if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                    // The agent's own requests carry ids too: only a message without a method
                    // is the reply we are waiting for.
                    if let (Some(method), Some(id)) = (v.get("method").and_then(Value::as_str), v.get("id")) {
                        send_rpc(stdin, answer_agent_request(method, id, v.get("params"))).await?;
                        continue;
                    }
                    if v.get("id").and_then(Value::as_i64) == Some(expect_id) {
                        return Ok(v);
                    }
                    for ev in adapters::parse_line(StreamMode::AcpRpc, &line) {
                        dispatch_parsed(turn_id, ev, emit, &mut saw_text, &mut saw_error);
                    }
                }
            }
        }
    }
}

/// Beryl's answer to a request from the agent. Canvas chats offer no file system or terminal,
/// and there is no permission card yet, so anything that asks for permission is declined: the
/// agent's work on the canvas goes through Beryl's MCP tools, which need none.
fn answer_agent_request(method: &str, id: &Value, params: Option<&Value>) -> Value {
    if method == "session/request_permission" {
        let options = params
            .and_then(|p| p.get("options"))
            .and_then(Value::as_array);
        let reject = options.and_then(|o| {
            o.iter().find(|x| {
                x.get("kind")
                    .and_then(Value::as_str)
                    .is_some_and(|k| k.starts_with("reject"))
            })
        });
        let outcome = match reject.and_then(|r| r.get("optionId")) {
            Some(option_id) => json!({ "outcome": "selected", "optionId": option_id }),
            None => json!({ "outcome": "cancelled" }),
        };
        return json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } });
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("{method} is not offered in canvas chats") } })
}

fn rpc_error(v: &Value) -> Option<String> {
    v.get("error").map(|e| {
        e.get("message")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| e.to_string())
    })
}

fn dispatch_parsed(
    turn_id: &str,
    ev: ParsedEvent,
    emit: &impl Fn(AgentTurnEvent),
    saw_text: &mut bool,
    saw_error: &mut Option<String>,
) {
    match ev {
        ParsedEvent::SessionId(session_id) => emit(AgentTurnEvent::SessionId {
            turn_id: turn_id.to_owned(),
            session_id,
        }),
        ParsedEvent::TextDelta(text) => {
            *saw_text = true;
            emit(AgentTurnEvent::TextDelta {
                turn_id: turn_id.to_owned(),
                text,
            });
        }
        ParsedEvent::ThoughtDelta(text) => emit(AgentTurnEvent::ThoughtDelta {
            turn_id: turn_id.to_owned(),
            text,
        }),
        ParsedEvent::ToolUse { id, name, summary } => {
            emit(AgentTurnEvent::ToolUse {
                turn_id: turn_id.to_owned(),
                id,
                name,
                summary,
            });
        }
        ParsedEvent::ToolResult { id, ok, summary } => {
            emit(AgentTurnEvent::ToolResult {
                turn_id: turn_id.to_owned(),
                id,
                ok,
                summary,
            });
        }
        ParsedEvent::Error(e) => *saw_error = Some(e),
    }
}

fn attach_job(child: &tokio::process::Child, handle: &Arc<TurnHandle>) {
    #[cfg(windows)]
    if let (Some(raw), Ok(job)) = (child.raw_handle(), ProcessJob::new()) {
        let job = Arc::new(job);
        if job.assign_raw_handle(raw).is_ok() {
            *handle.job.lock().unwrap_or_else(|e| e.into_inner()) = Some(job);
        }
    }
    #[cfg(not(windows))]
    let _ = (child, handle);
}
