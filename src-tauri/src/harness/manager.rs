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

/// The default number of turns at once (BUILD §9).
pub const MAX_CONCURRENT: usize = 4;
/// The most Settings allows.
pub const LIMIT_MAX: usize = 8;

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
    /// `acp` (the default where the agent has an ACP side) or `direct`.
    pub protocol: Option<String>,
    /// The thread's access mode: `supervised`, `auto-edits` (the canvas default), `auto`, `full`.
    pub access: Option<String>,
    /// Tool calls the user allowed "always" in this thread.
    pub allowed_tools: Option<Vec<String>>,
    /// Images attached to the message.
    pub images: Option<Vec<ImageAttachment>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImageAttachment {
    pub mime_type: String,
    /// Base64, without a `data:` prefix.
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PermissionChoice {
    pub id: String,
    pub name: String,
    /// ACP option kind: `allow_once`, `allow_always`, `reject_once`, `reject_always`.
    pub kind: String,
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
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum AgentTurnEvent {
    Started {
        turn_id: String,
        agent_id: String,
        model_id: Option<String>,
        /// `acp` or `direct`.
        protocol: String,
        /// The MCP client name of this turn, so `set_status` lines reach its message.
        client: Option<String>,
    },
    /// The agent's plan, whole each time it changes.
    Plan {
        turn_id: String,
        entries: Vec<adapters::PlanEntry>,
    },
    /// The agent asks to do something the thread's access mode does not allow by itself.
    Permission {
        turn_id: String,
        request_id: String,
        title: String,
        /// The ACP tool kind (`read`, `edit`, `execute` …).
        tool_kind: Option<String>,
        options: Vec<PermissionChoice>,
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
    /// Permission cards waiting for the user, by request id.
    permissions: Mutex<HashMap<String, tokio::sync::oneshot::Sender<Option<String>>>>,
}

impl TurnHandle {
    fn new() -> Self {
        Self {
            cancel: Arc::new(Notify::new()),
            cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            job: Mutex::new(None),
            permissions: Mutex::new(HashMap::new()),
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
    /// The cap in force; the semaphore holds `MAX_CONCURRENT` permits, the rest are parked here.
    limit: Mutex<usize>,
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
            limit: Mutex::new(MAX_CONCURRENT),
            turns: Mutex::new(HashMap::new()),
            running: std::sync::atomic::AtomicU32::new(0),
            queued: std::sync::atomic::AtomicU32::new(0),
        }
    }

    pub fn status(&self) -> AgentManagerStatus {
        AgentManagerStatus {
            running: self.running.load(std::sync::atomic::Ordering::Acquire),
            queued: self.queued.load(std::sync::atomic::Ordering::Acquire),
            max_concurrent: *self.limit.lock().unwrap_or_else(|e| e.into_inner()) as u32,
        }
    }

    /// Sets how many turns run at once (Settings → Agents), 1 to `LIMIT_MAX`. Raising it frees
    /// waiting turns now; lowering it takes immediately free permits synchronously and parks any
    /// remaining in-flight slots as running turns finish, never cancelling one.
    pub fn set_limit(&self, n: u8) {
        let n = (n as usize).clamp(1, LIMIT_MAX);
        let mut cur = self.limit.lock().unwrap_or_else(|e| e.into_inner());
        if n > *cur {
            self.permits.add_permits(n - *cur);
        } else if n < *cur {
            let mut take = (*cur - n) as u32;
            // Drain any currently idle permits right away so an immediate start_turn sees the new cap.
            while take > 0 {
                if let Ok(p) = self.permits.clone().try_acquire_owned() {
                    p.forget();
                    take -= 1;
                } else {
                    break;
                }
            }
            if take > 0 {
                let permits = self.permits.clone();
                let park = async move {
                    if let Ok(p) = permits.acquire_many_owned(take).await {
                        p.forget();
                    }
                };
                if let Ok(rt) = tokio::runtime::Handle::try_current() {
                    rt.spawn(park);
                } else {
                    tauri::async_runtime::spawn(park);
                }
            }
        }
        *cur = n;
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

    /// Delivers the user's answer to a waiting permission card.
    pub fn answer_permission(
        &self,
        turn_id: &str,
        request_id: &str,
        option_id: Option<String>,
    ) -> bool {
        let handle = self
            .turns
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(turn_id)
            .cloned();
        let Some(h) = handle else {
            return false;
        };
        let tx = h
            .permissions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(request_id);
        tx.is_some_and(|tx| tx.send(option_id).is_ok())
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
        tracing::info!(turn = %turn_id, agent = %req.agent_id, model = ?req.model_id, protocol = ?req.protocol, "turn starting");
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

        let mcp_inj = {
            let mcp = app.state::<Arc<Mcp>>();
            let client_name = format!("{}-{}", req.agent_id, &turn_id[..6]);
            mcp.url().map(|url| McpInjection {
                url,
                bearer_token: mcp.session_token(&client_name),
                client_name,
            })
        };
        // The turn's token stops working however the turn ends.
        let _session = mcp_inj.as_ref().map(|m| {
            SessionGuard(
                app.state::<Arc<Mcp>>().inner().clone(),
                m.client_name.clone(),
            )
        });

        let cwd = req
            .project_dir
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        // ACP is the default wherever the agent has an ACP side (natively or through an
        // installed registry adapter); otherwise, or when asked, Direct mode.
        let acp_launch = (req.protocol.as_deref() != Some("direct"))
            .then(|| super::acp::launch(&app, &req.agent_id, &exe_path))
            .flatten();
        let protocol = if acp_launch.is_some() || req.agent_id == "antigravity" {
            "acp"
        } else {
            "direct"
        };
        emit(AgentTurnEvent::Started {
            turn_id: turn_id.clone(),
            agent_id: req.agent_id.clone(),
            model_id: req.model_id.clone(),
            protocol: protocol.into(),
            client: mcp_inj.as_ref().map(|m| m.client_name.clone()),
        });
        let built = match acp_launch {
            Some((program, args)) => Ok(adapters::acp_spec(
                program,
                args,
                req.model_id.as_deref(),
                req.effort.as_deref(),
                &req.prompt,
            )),
            None => adapters::build_launch(
                &req.agent_id,
                &exe_path,
                req.model_id.as_deref(),
                req.effort.as_deref(),
                &req.prompt,
                req.resume_id.as_deref(),
                mcp_inj.as_ref(),
                req.access.as_deref().unwrap_or("auto-edits"),
            ),
        };
        let spec = match built {
            Ok(s) => s,
            Err(e) => {
                self.running
                    .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                self.finish_turn(&turn_id, &emit, "failed", Some(e));
                return;
            }
        };

        let result = if spec.mode == StreamMode::AcpRpc {
            let allowed = req.allowed_tools.clone().unwrap_or_default();
            let images = req.images.clone().unwrap_or_default();
            let turn = AcpTurn {
                access: req.access.as_deref().unwrap_or("auto-edits"),
                allowed: &allowed,
                images: &images,
                resume: req.resume_id.as_deref(),
            };
            run_acp_turn(
                &spec,
                &cwd,
                mcp_inj.as_ref(),
                &turn,
                &turn_id,
                &handle,
                &emit,
            )
            .await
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

/// What one ACP turn needs beyond its launch: the thread's access mode and "always" list, the
/// images to send, the session to resume, and the MCP client name for the stdio shim.
struct AcpTurn<'a> {
    access: &'a str,
    allowed: &'a [String],
    images: &'a [ImageAttachment],
    resume: Option<&'a str>,
}

/// Runs one ACP turn: `initialize` (no file system or terminal for canvas chats), cached-login
/// `authenticate` when the agent asks for it, `session/load` or `session/new` with Beryl's MCP
/// server (HTTP if the agent takes it, else the stdio shim), the model, effort and access mode
/// as session settings, then `session/prompt` with text and images.
async fn run_acp_turn(
    spec: &adapters::LaunchSpec,
    cwd: &std::path::Path,
    mcp: Option<&McpInjection>,
    turn: &AcpTurn<'_>,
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
    let mut rpc = Rpc {
        lines: &mut lines,
        stdin: &mut stdin,
        turn,
        turn_id,
        handle,
        emit,
        next: 1,
        allowed_now: Vec::new(),
    };

    let init = rpc
        .call(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
                "clientInfo": { "name": "beryl", "version": env!("CARGO_PKG_VERSION") }
            }),
            false,
        )
        .await?;
    let init = ok_result(init)?;
    let caps = init
        .get("agentCapabilities")
        .cloned()
        .unwrap_or(Value::Null);
    let http = caps
        .pointer("/mcpCapabilities/http")
        .and_then(Value::as_bool)
        == Some(true);
    let takes_images = caps
        .pointer("/promptCapabilities/image")
        .and_then(Value::as_bool)
        == Some(true);
    let can_load = caps.get("loadSession").and_then(Value::as_bool) == Some(true);

    let mcp_servers = match mcp {
        Some(m) if http => json!([{
            "type": "http",
            "name": "beryl",
            "url": m.url,
            "headers": [{ "name": "Authorization", "value": format!("Bearer {}", m.bearer_token) }]
        }]),
        Some(m) => {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            json!([{
                "name": "beryl",
                "command": exe.display().to_string(),
                "args": ["mcp", "--client", m.client_name],
                "env": []
            }])
        }
        None => json!([]),
    };

    // Resume the thread's session when the agent can load it; its replayed history stays quiet.
    let mut session_id = None;
    let mut session = Value::Null;
    if let (Some(sid), true) = (turn.resume, can_load) {
        let res = rpc
            .call(
                "session/load",
                json!({ "sessionId": sid, "cwd": cwd.display().to_string(), "mcpServers": mcp_servers }),
                true,
            )
            .await?;
        if res.get("error").is_none() {
            session_id = Some(sid.to_owned());
            session = res.get("result").cloned().unwrap_or(Value::Null);
        }
    }
    let session_id = match session_id {
        Some(s) => s,
        None => {
            let new_params = json!({ "cwd": cwd.display().to_string(), "mcpServers": mcp_servers });
            let mut res = rpc.call("session/new", new_params.clone(), false).await?;
            // Signed out: use a stored token if the agent has one (Grok `cached_token`), never an
            // interactive login or a key; otherwise the user signs in with the agent's own tool.
            if res.get("error").is_some() {
                for method_id in agents::cached_auth_methods(&init) {
                    let auth = rpc
                        .call("authenticate", json!({ "methodId": method_id }), false)
                        .await?;
                    if auth.get("error").is_none() {
                        res = rpc.call("session/new", new_params.clone(), false).await?;
                        break;
                    }
                }
            }
            session = ok_result(res)?;
            session
                .get("sessionId")
                .and_then(Value::as_str)
                .ok_or("ACP session/new returned no sessionId")?
                .to_owned()
        }
    };
    emit(AgentTurnEvent::SessionId {
        turn_id: turn_id.to_owned(),
        session_id: session_id.clone(),
    });

    // Model and effort through the agent's own settings; one it refuses keeps its default.
    for (category, value) in &spec.acp_config {
        let option_id = session
            .get("configOptions")
            .and_then(Value::as_array)
            .and_then(|opts| {
                opts.iter().find(|o| {
                    o.get("category").and_then(Value::as_str) == Some(category)
                        || o.get("id").and_then(Value::as_str) == Some(category)
                })
            })
            .and_then(|o| o.get("id").and_then(Value::as_str))
            .map(str::to_owned);
        let res = match option_id {
            Some(config_id) => {
                rpc.call(
                    "session/set_config_option",
                    json!({ "sessionId": session_id, "configId": config_id, "value": value }),
                    false,
                )
                .await?
            }
            None if category == "model" && session.get("models").is_some() => {
                rpc.call(
                    "session/set_model",
                    json!({ "sessionId": session_id, "modelId": value }),
                    false,
                )
                .await?
            }
            None => continue,
        };
        // Choosing a model can change the session's options (its effort levels): read them again.
        if let Some(opts) = res.pointer("/result/configOptions") {
            session["configOptions"] = opts.clone();
        }
    }

    // The access mode, as the agent's own session mode where it has a matching one.
    let offered: Vec<String> = session
        .pointer("/modes/availableModes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect();
    let current = session
        .pointer("/modes/currentModeId")
        .and_then(Value::as_str);
    if let Some(mode) =
        super::acp::session_mode(turn.access, &offered).filter(|m| Some(m.as_str()) != current)
    {
        let _ = rpc
            .call(
                "session/set_mode",
                json!({ "sessionId": session_id, "modeId": mode }),
                false,
            )
            .await?;
    }

    let mut prompt =
        vec![json!({ "type": "text", "text": spec.stdin_prompt.as_deref().unwrap_or("") })];
    if !turn.images.is_empty() {
        if takes_images {
            for img in turn.images {
                prompt
                    .push(json!({ "type": "image", "mimeType": img.mime_type, "data": img.data }));
            }
        } else {
            emit(AgentTurnEvent::Status {
                turn_id: turn_id.to_owned(),
                text: "This agent does not take images; they were not sent.".into(),
            });
        }
    }
    let res = rpc
        .call(
            "session/prompt",
            json!({ "sessionId": session_id, "prompt": prompt }),
            false,
        )
        .await?;
    let _ = child.kill().await;
    ok_result(res).map(|_| ())
}

fn ok_result(v: Value) -> Result<Value, String> {
    match rpc_error(&v) {
        Some(e) => Err(e),
        None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
    }
}

/// Revokes a turn's MCP session token when dropped.
struct SessionGuard(Arc<Mcp>, String);

impl Drop for SessionGuard {
    fn drop(&mut self) {
        self.0.end_session(&self.1);
    }
}

/// The dock's own "Always for this chat" answer, for agents that offer no such option.
pub const ALWAYS: &str = "beryl:always";

/// One ACP connection: sends requests, answers the agent's own requests, and streams
/// `session/update` notifications to the dock while it waits.
struct Rpc<'a, 'b, E: Fn(AgentTurnEvent)> {
    lines: &'a mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    stdin: &'a mut tokio::process::ChildStdin,
    turn: &'a AcpTurn<'b>,
    turn_id: &'a str,
    handle: &'a Arc<TurnHandle>,
    emit: &'a E,
    next: i64,
    /// Titles the user allowed "always" during this turn, for agents with no such option.
    allowed_now: Vec<String>,
}

impl<E: Fn(AgentTurnEvent)> Rpc<'_, '_, E> {
    /// Sends `method` and returns the whole reply. With `quiet`, updates that arrive meanwhile
    /// (a loaded session replaying its history) are not shown.
    async fn call(&mut self, method: &str, params: Value, quiet: bool) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        tracing::info!(turn = self.turn_id, method, "ACP request");
        send_rpc(
            self.stdin,
            json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
        )
        .await?;
        let mut saw_text = false;
        let mut saw_error = None;
        loop {
            let line = tokio::select! {
                biased;
                _ = self.handle.cancel.notified() => return Err("cancelled".into()),
                l = self.lines.next_line() => match l {
                    Ok(Some(l)) => l,
                    Ok(None) => return Err(saw_error.unwrap_or_else(|| "the agent closed before answering".into())),
                    Err(e) => return Err(format!("ACP read: {e}")),
                },
            };
            let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            // The agent's own requests carry ids too: only a message without a method is a reply.
            if let (Some(m), Some(rid)) = (v.get("method").and_then(Value::as_str), v.get("id")) {
                let answer = self.answer(m, rid, v.get("params")).await?;
                send_rpc(self.stdin, answer).await?;
                continue;
            }
            if v.get("id").and_then(Value::as_i64) == Some(id) {
                tracing::info!(
                    turn = self.turn_id,
                    method,
                    error = v.get("error").is_some(),
                    "ACP reply"
                );
                return Ok(v);
            }
            if !quiet {
                for ev in adapters::parse_line(StreamMode::AcpRpc, &line) {
                    dispatch_parsed(self.turn_id, ev, self.emit, &mut saw_text, &mut saw_error);
                }
            }
        }
    }

    /// Beryl's answer to a request from the agent. Canvas chats offer no file system or
    /// terminal; a permission request is settled by the access mode, or by the user on a card.
    async fn answer(
        &mut self,
        method: &str,
        id: &Value,
        params: Option<&Value>,
    ) -> Result<Value, String> {
        if method != "session/request_permission" {
            return Ok(
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("{method} is not offered in canvas chats") } }),
            );
        }
        let call = params.and_then(|p| p.get("toolCall"));
        let title = call
            .and_then(|c| c.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("A tool")
            .to_owned();
        let kind = call
            .and_then(|c| c.get("kind"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let options: Vec<PermissionChoice> = params
            .and_then(|p| p.get("options"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|o| {
                Some(PermissionChoice {
                    id: o.get("optionId")?.as_str()?.to_owned(),
                    name: o
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    kind: o
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                })
            })
            .collect();
        let pick = |prefix: &str| {
            options
                .iter()
                .find(|o| o.kind.starts_with(prefix))
                .map(|o| o.id.clone())
        };
        let allowed: Vec<String> = self
            .turn
            .allowed
            .iter()
            .chain(&self.allowed_now)
            .cloned()
            .collect();
        let chosen = match super::acp::decide(self.turn.access, &allowed, &title, kind.as_deref()) {
            super::acp::Decision::Allow => pick("allow_once").or_else(|| pick("allow")),
            super::acp::Decision::Ask => {
                let request_id = match id {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                let (tx, rx) = tokio::sync::oneshot::channel();
                self.handle
                    .permissions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(request_id.clone(), tx);
                (self.emit)(AgentTurnEvent::Permission {
                    turn_id: self.turn_id.to_owned(),
                    request_id: request_id.clone(),
                    title: title.clone(),
                    tool_kind: kind.clone(),
                    options: options.clone(),
                });
                let answer = tokio::select! {
                    a = rx => a.ok().flatten(),
                    _ = self.handle.cancel.notified() => None,
                };
                self.handle
                    .permissions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&request_id);
                // `beryl:always`: the agent offers no "always" option, so Beryl remembers the
                // title for this thread and answers this request with "allow once".
                if answer.as_deref() == Some(ALWAYS) {
                    self.allowed_now.push(title.clone());
                    pick("allow_always")
                        .or_else(|| pick("allow_once"))
                        .or_else(|| pick("allow"))
                } else {
                    answer.filter(|a| options.iter().any(|o| &o.id == a))
                }
            }
        };
        let outcome = match chosen {
            Some(option_id) => json!({ "outcome": "selected", "optionId": option_id }),
            None => json!({ "outcome": "cancelled" }),
        };
        Ok(json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } }))
    }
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
        ParsedEvent::Plan(entries) => emit(AgentTurnEvent::Plan {
            turn_id: turn_id.to_owned(),
            entries,
        }),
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

#[cfg(test)]
mod event_shape {
    /// The dock reads `turnId`, `requestId` …: fields inside each event are camelCase too.
    #[test]
    fn events_serialize_camel_case_fields() {
        let v = serde_json::to_value(super::AgentTurnEvent::TextDelta {
            turn_id: "t".into(),
            text: "x".into(),
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "kind": "textDelta", "turnId": "t", "text": "x" })
        );
    }

    #[tokio::test]
    async fn set_limit_raises_lowers_and_parks_in_flight_permits() {
        let mgr = super::AgentManager::new();
        assert_eq!(mgr.status().max_concurrent, 4);
        assert_eq!(mgr.permits.available_permits(), 4);

        // Lowering while idle takes free permits immediately (no race for next start_turn).
        mgr.set_limit(1);
        assert_eq!(mgr.status().max_concurrent, 1);
        assert_eq!(mgr.permits.available_permits(), 1);

        // Clamping to 1..=LIMIT_MAX.
        mgr.set_limit(0);
        assert_eq!(mgr.status().max_concurrent, 1);
        assert_eq!(mgr.permits.available_permits(), 1);
        mgr.set_limit(99);
        assert_eq!(mgr.status().max_concurrent, super::LIMIT_MAX as u32);
        assert_eq!(mgr.permits.available_permits(), super::LIMIT_MAX);

        // Lowering while permits are held parks them as running turns release, without cancelling.
        mgr.set_limit(3);
        let p1 = mgr.permits.clone().try_acquire_owned().unwrap();
        let p2 = mgr.permits.clone().try_acquire_owned().unwrap();
        let p3 = mgr.permits.clone().try_acquire_owned().unwrap();
        assert_eq!(mgr.permits.available_permits(), 0);

        mgr.set_limit(1);
        assert_eq!(mgr.status().max_concurrent, 1);
        drop(p1);
        drop(p2);
        tokio::task::yield_now().await;
        // Two released permits were parked; one turn (p3) is still running so 0 free.
        assert_eq!(mgr.permits.available_permits(), 0);
        drop(p3);
        tokio::task::yield_now().await;
        // Now all 3 finished, leaving exactly the new cap of 1 available.
        assert_eq!(mgr.permits.available_permits(), 1);

        // Raising wakes a waiter immediately.
        let held = mgr.permits.clone().try_acquire_owned().unwrap();
        let permits = mgr.permits.clone();
        let waiter = tokio::spawn(async move { permits.acquire_owned().await.is_ok() });
        tokio::task::yield_now().await;
        assert!(!waiter.is_finished());
        mgr.set_limit(2);
        assert!(waiter.await.unwrap());
        drop(held);
    }
}
