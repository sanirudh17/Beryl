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

/// Pictures for an agent that cannot take them inline (Direct mode, or an ACP agent without image
/// prompts): written to files in the temp folder, named in a line the prompt ends with, so the
/// agent opens them with its own file tools. None when there are none or none could be written.
fn images_as_files(turn_id: &str, images: &[ImageAttachment]) -> Option<String> {
    use base64::Engine as _;
    if images.is_empty() {
        return None;
    }
    let root = std::env::temp_dir().join("beryl-attachments");
    // Earlier turns' pictures are gone after a day.
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 86_400);
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let dir = root.join(turn_id);
    std::fs::create_dir_all(&dir).ok()?;
    let mut paths = Vec::new();
    for (i, img) in images.iter().enumerate() {
        let ext = match img.mime_type.as_str() {
            "image/jpeg" => "jpg",
            "image/webp" => "webp",
            "image/gif" => "gif",
            _ => "png",
        };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(img.data.as_bytes()) else { continue };
        let path = dir.join(format!("image-{}.{ext}", i + 1));
        if std::fs::write(&path, bytes).is_ok() {
            paths.push(path.display().to_string());
        }
    }
    (!paths.is_empty()).then(|| {
        format!(
            "\n\nPictures with this message (open each before you start; they are part of the instruction):\n{}",
            paths.join("\n")
        )
    })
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
    /// Started agents waiting for their next message.
    warm: Mutex<Vec<WarmAcp>>,
    /// Agents being started ahead of a message, by key, so one is started at a time.
    warming: Mutex<std::collections::HashSet<String>>,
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
            warm: Mutex::new(Vec::new()),
            warming: Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// Takes a kept agent for this key: the chat's own session first, then an unused one for a
    /// new chat, then any (it opens a session, but skips starting the agent).
    fn take_warm(&self, key: &str, resume: Option<&str>) -> Option<WarmAcp> {
        let mut pool = self.warm.lock().unwrap_or_else(|e| e.into_inner());
        pool.retain_mut(|w| {
            w.idle_since.elapsed() < WARM_IDLE && matches!(w.child.try_wait(), Ok(None))
        });
        let at = |f: &dyn Fn(&WarmAcp) -> bool| pool.iter().position(|w| w.key == key && f(w));
        let i = resume
            .and_then(|r| at(&|w| w.session_id == r))
            .or_else(|| resume.is_none().then(|| at(&|w| w.fresh)).flatten())
            .or_else(|| at(&|_| true))?;
        Some(pool.swap_remove(i))
    }

    /// Keeps a started agent for a while; the oldest goes past `WARM_MAX`.
    fn put_warm(self: &Arc<Self>, w: WarmAcp) {
        let mut pool = self.warm.lock().unwrap_or_else(|e| e.into_inner());
        pool.push(w);
        while pool.len() > WARM_MAX {
            let oldest = (0..pool.len())
                .min_by_key(|&i| pool[i].idle_since)
                .unwrap_or(0);
            pool.swap_remove(oldest);
        }
        drop(pool);
        // Ended agents go once they have waited too long (dropping one ends its process).
        let me = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(WARM_IDLE + std::time::Duration::from_secs(1)).await;
            if let Some(me) = me.upgrade() {
                me.warm
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .retain(|w| w.idle_since.elapsed() < WARM_IDLE);
            }
        });
    }

    /// Starts an agent and opens a session before the first message (the dock calls this when
    /// the message box gets focus), so that message goes straight to the prompt.
    pub async fn prewarm(
        self: Arc<Self>,
        app: AppHandle,
        agent_id: String,
        project_dir: Option<String>,
    ) -> Result<bool, String> {
        let Some(exe_path) = agents::detect()
            .into_iter()
            .find(|a| a.id == agent_id)
            .and_then(|a| a.path)
        else {
            return Ok(false);
        };
        let cwd = project_dir
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let Some((program, args)) = super::acp::launch(&app, &agent_id, &exe_path) else {
            return Ok(false);
        };
        let key = warm_key(&agent_id, &program, &args, &cwd);
        let ready = self
            .warm
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|w| w.key == key && w.fresh);
        if ready
            || !self
                .warming
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(key.clone())
        {
            return Ok(false);
        }
        let started = std::time::Instant::now();
        let env = super::acp::launch_env(&app, &agent_id, &exe_path);
        let out = self.start_warm(&app, &agent_id, key.clone(), program, args, env, &cwd).await;
        self.warming
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        match out {
            Ok(w) => {
                tracing::info!(agent = %agent_id, ms = started.elapsed().as_millis() as u64, "agent started ahead of the message");
                self.put_warm(w);
                Ok(true)
            }
            Err(e) => {
                tracing::info!(agent = %agent_id, error = %e, "could not start the agent ahead");
                Ok(false)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_warm(
        &self,
        app: &AppHandle,
        agent_id: &str,
        key: String,
        program: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
        cwd: &std::path::Path,
    ) -> Result<WarmAcp, String> {
        let bytes: [u8; 6] = rand::rng().random();
        let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let mcp = new_injection(app, agent_id, &id);
        let guard = guard_for(app, mcp.as_ref());
        let mut spec = adapters::acp_spec(program, args, None, None, "");
        spec.env = env;
        let handle = Arc::new(TurnHandle::new());
        let (child, mut stdin, mut lines) = spawn_acp(&spec, cwd, &handle)?;
        let turn = AcpTurn {
            access: "auto-edits",
            allowed: &[],
            images: &[],
            resume: None,
        };
        let emit = |_: AgentTurnEvent| {};
        let mut rpc = Rpc {
            lines: &mut lines,
            stdin: &mut stdin,
            turn: &turn,
            turn_id: "warm",
            handle: &handle,
            emit: &emit,
            next: 1,
            allowed_now: Vec::new(),
            inputs: HashMap::new(),
        };
        let init = initialize(&mut rpc).await?;
        let http = init
            .pointer("/agentCapabilities/mcpCapabilities/http")
            .and_then(Value::as_bool)
            == Some(true);
        let res = rpc
            .call(
                "session/new",
                json!({ "cwd": cwd.display().to_string(), "mcpServers": mcp_servers(mcp.as_ref(), http && !super::acp::needs_bridge(&spec.env))? }),
                false,
            )
            .await?;
        let session = ok_result(res)?;
        let session_id = session
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or("ACP session/new returned no sessionId")?
            .to_owned();
        let next = rpc.next;
        let job = handle.job.lock().unwrap_or_else(|e| e.into_inner()).take();
        Ok(WarmAcp {
            key,
            child,
            stdin,
            lines,
            next,
            init,
            session_id,
            session,
            fresh: true,
            mcp,
            guard,
            job,
            idle_since: std::time::Instant::now(),
        })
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
        // A kept agent (pre-started, or left from this chat's last turn) skips the start-up.
        let key = acp_launch
            .as_ref()
            .map(|(program, args)| warm_key(&req.agent_id, program, args, &cwd));
        let mut warm = key
            .as_deref()
            .and_then(|k| self.take_warm(k, req.resume_id.as_deref()));
        // The turn's token stops working however the turn ends, unless the agent is kept.
        let (mcp_inj, guard) = match warm.as_mut() {
            Some(w) => (w.mcp.clone(), w.guard.take()),
            None => {
                let inj = new_injection(&app, &req.agent_id, &turn_id);
                let guard = guard_for(&app, inj.as_ref());
                (inj, guard)
            }
        };
        // Beryl's own questions follow the chat's access mode too: Full access is never asked
        // (D-232). Set every turn, since a kept agent's chat may have changed mode.
        if let Some(inj) = &mcp_inj {
            app.state::<Arc<Mcp>>().set_full_access(&inj.client_name, req.access.as_deref() == Some("full"));
        }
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
            Some((program, args)) => {
                let mut spec = adapters::acp_spec(
                    program,
                    args,
                    req.model_id.as_deref(),
                    req.effort.as_deref(),
                    &req.prompt,
                );
                spec.env = super::acp::launch_env(&app, &req.agent_id, &exe_path);
                Ok(spec)
            }
            // Direct mode has no way to pass pictures inline: they go as files the prompt names.
            None => adapters::build_launch(
                &req.agent_id,
                &exe_path,
                req.model_id.as_deref(),
                req.effort.as_deref(),
                &match images_as_files(&turn_id, req.images.as_deref().unwrap_or_default()) {
                    Some(tail) => format!("{}{tail}", req.prompt),
                    None => req.prompt.clone(),
                },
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
            let keep = key.map(|key| Keep {
                key,
                mcp: mcp_inj.clone(),
                guard,
            });
            match run_acp_turn(
                &spec,
                &cwd,
                mcp_inj.as_ref(),
                &turn,
                &turn_id,
                &handle,
                &emit,
                warm,
                keep,
            )
            .await
            {
                Ok(Some(kept)) if !handle.is_cancelled() => {
                    if let Some(m) = &kept.mcp {
                        app.state::<Arc<Mcp>>().end_turn(&m.client_name);
                    }
                    self.put_warm(kept);
                    Ok(())
                }
                other => other.map(|_| ()),
            }
        } else {
            let out = run_direct_turn(&spec, &cwd, &turn_id, &handle, &emit).await;
            // Only now: dropping it revokes the token the agent works with.
            drop(guard);
            out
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
#[allow(clippy::too_many_arguments)]
async fn run_acp_turn(
    spec: &adapters::LaunchSpec,
    cwd: &std::path::Path,
    mcp: Option<&McpInjection>,
    turn: &AcpTurn<'_>,
    turn_id: &str,
    handle: &Arc<TurnHandle>,
    emit: &impl Fn(AgentTurnEvent),
    warm: Option<WarmAcp>,
    keep: Option<Keep>,
) -> Result<Option<WarmAcp>, String> {
    let (mut child, mut stdin, mut lines, next, init, ready) = match warm {
        Some(w) => {
            if let Some(job) = &w.job {
                *handle.job.lock().unwrap_or_else(|e| e.into_inner()) = Some(job.clone());
            }
            let ready = (w.session_id, w.session, w.fresh);
            (w.child, w.stdin, w.lines, w.next, Some(w.init), Some(ready))
        }
        None => {
            let (child, stdin, lines) = spawn_acp(spec, cwd, handle)?;
            (child, stdin, lines, 1, None, None)
        }
    };
    drain(&mut lines).await;
    let mut rpc = Rpc {
        lines: &mut lines,
        stdin: &mut stdin,
        turn,
        turn_id,
        handle,
        emit,
        next,
        allowed_now: Vec::new(),
            inputs: HashMap::new(),
    };

    let init = match init {
        Some(init) => init,
        None => initialize(&mut rpc).await?,
    };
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

    let mcp_servers = mcp_servers(mcp, http && !super::acp::needs_bridge(&spec.env))?;

    // A kept session serves the same chat again, or (unused) a new one.
    let mut session_id = None;
    let mut session = Value::Null;
    if let Some((sid, sess, fresh)) = ready
        && ((fresh && turn.resume.is_none()) || turn.resume == Some(sid.as_str()))
    {
        session_id = Some(sid);
        session = sess;
    }
    // Resume the thread's session when the agent can load it; its replayed history stays quiet.
    if let (None, Some(sid), true) = (&session_id, turn.resume, can_load) {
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

    let mut text = spec.stdin_prompt.as_deref().unwrap_or("").to_owned();
    // An agent without image prompts gets the pictures as files instead.
    if !takes_images && let Some(tail) = images_as_files(turn_id, turn.images) {
        text.push_str(&tail);
    }
    let mut prompt = vec![json!({ "type": "text", "text": text })];
    if takes_images {
        for img in turn.images {
            prompt.push(json!({ "type": "image", "mimeType": img.mime_type, "data": img.data }));
        }
    }
    let res = rpc
        .call(
            "session/prompt",
            json!({ "sessionId": session_id, "prompt": prompt }),
            false,
        )
        .await?;
    let next = rpc.next;
    ok_result(res)?;
    // Keep the agent and its session for this chat's next message.
    match keep {
        Some(k) => Ok(Some(WarmAcp {
            key: k.key,
            child,
            stdin,
            lines,
            next,
            init,
            session_id,
            session,
            fresh: false,
            mcp: k.mcp,
            guard: k.guard,
            job: handle.job.lock().unwrap_or_else(|e| e.into_inner()).take(),
            idle_since: std::time::Instant::now(),
        })),
        None => {
            let _ = child.kill().await;
            Ok(None)
        }
    }
}

/// How long a kept agent waits for the next message, and how many are kept at once.
const WARM_IDLE: std::time::Duration = std::time::Duration::from_secs(600);
const WARM_MAX: usize = 2;

/// A started ACP agent kept between turns: its process, its `initialize` answer and one session.
/// Starting an agent costs seconds (`initialize`, then `session/new`); a kept one answers at once.
pub(crate) struct WarmAcp {
    key: String,
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    lines: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    next: i64,
    init: Value,
    session_id: String,
    session: Value,
    /// No message has used the session yet: it is ready for a new chat.
    fresh: bool,
    mcp: Option<McpInjection>,
    guard: Option<SessionGuard>,
    job: Option<Arc<ProcessJob>>,
    idle_since: std::time::Instant,
}

/// What a turn needs to hand its agent back to the pool.
struct Keep {
    key: String,
    mcp: Option<McpInjection>,
    guard: Option<SessionGuard>,
}

/// Same agent, same program, same folder: the same kept agent serves.
fn warm_key(agent: &str, program: &str, args: &[String], cwd: &std::path::Path) -> String {
    format!("{agent}|{program}|{}|{}", args.join(" "), cwd.display())
}

/// A turn's MCP client name and token (`<agent>-<6 hex>`).
fn new_injection(app: &AppHandle, agent_id: &str, turn_id: &str) -> Option<McpInjection> {
    let mcp = app.state::<Arc<Mcp>>();
    let client_name = format!("{agent_id}-{}", &turn_id[..6]);
    mcp.url().map(|url| McpInjection {
        url,
        bearer_token: mcp.session_token(&client_name),
        client_name,
    })
}

fn guard_for(app: &AppHandle, inj: Option<&McpInjection>) -> Option<SessionGuard> {
    inj.map(|m| {
        SessionGuard(
            app.state::<Arc<Mcp>>().inner().clone(),
            m.client_name.clone(),
        )
    })
}

/// Starts an ACP agent with piped stdio, inside the turn's kill-on-close job.
#[allow(clippy::type_complexity)]
fn spawn_acp(
    spec: &adapters::LaunchSpec,
    cwd: &std::path::Path,
    handle: &Arc<TurnHandle>,
) -> Result<
    (
        tokio::process::Child,
        tokio::process::ChildStdin,
        tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    ),
    String,
> {
    let mut cmd = adapters::configure_command(spec, cwd)?;
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start ACP agent: {e}"))?;
    attach_job(&child, handle);
    let stdin = child.stdin.take().ok_or("ACP stdin unavailable")?;
    let lines = BufReader::new(child.stdout.take().ok_or("ACP stdout unavailable")?).lines();
    Ok((child, stdin, lines))
}

/// Drops what a kept agent printed while it waited (late updates of the last turn).
async fn drain(lines: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>) {
    while let Ok(Ok(Some(_))) =
        tokio::time::timeout(std::time::Duration::from_millis(2), lines.next_line()).await
    {}
}

async fn initialize<E: Fn(AgentTurnEvent)>(rpc: &mut Rpc<'_, '_, E>) -> Result<Value, String> {
    let init = rpc
        .call(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
                "clientInfo": { "name": "beryl", "version": env!("BERYL_VERSION") }
            }),
            false,
        )
        .await?;
    ok_result(init)
}

/// Beryl's MCP server for `session/new`: HTTP if the agent takes it, else the stdio bridge to this
/// Beryl, with the turn's own token.
fn mcp_servers(mcp: Option<&McpInjection>, http: bool) -> Result<Value, String> {
    Ok(match mcp {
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
                "args": ["mcp", "--url", m.url, "--client", m.client_name],
                "env": [{ "name": super::super::mcp::shim::TOKEN_ENV, "value": m.bearer_token }]
            }])
        }
        None => json!([]),
    })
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
    /// What MCP calls were announced with, by call id.
    inputs: HashMap<String, Value>,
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
            if let Some(u) = v.pointer("/params/update")
                && let (Some(i), Some(raw)) = (u.get("toolCallId").and_then(Value::as_str), u.get("rawInput"))
                && raw.get("ServerName").is_some()
            {
                self.inputs.insert(i.to_owned(), raw.clone());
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
        // Some agents (Antigravity) title Beryl's tools without naming the server; the call's
        // input does, here or when the call was announced.
        let call_id = call.and_then(|c| c.get("toolCallId")).and_then(Value::as_str);
        let ours = call.is_some_and(|c| super::acp::is_beryl_call(&title, c.get("rawInput")))
            || call_id.and_then(|i| self.inputs.get(i)).is_some_and(|v| super::acp::is_beryl_call(&title, Some(v)));
        let decision = if ours {
            super::acp::Decision::Allow
        } else {
            super::acp::decide(self.turn.access, &allowed, &title, kind.as_deref())
        };
        let chosen = match decision {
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
        let message = e.get("message").and_then(Value::as_str);
        // "Internal error" says nothing; what went wrong is in `data`.
        let data = e.get("data");
        let details = data
            .and_then(|d| d.as_str().or_else(|| d.get("details").and_then(Value::as_str)))
            .map(str::trim)
            .filter(|d| !d.is_empty());
        match (message, details) {
            (Some("Internal error") | None, Some(d)) => d.to_owned(),
            (Some(m), Some(d)) if !m.contains(d) => format!("{m}: {d}"),
            (Some(m), _) => m.to_owned(),
            (None, None) => e.to_string(),
        }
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

#[cfg(test)]
mod pictures {
    use super::{ImageAttachment, images_as_files};

    /// Direct mode cannot pass pictures inline: they become files the prompt names, readable back.
    #[test]
    fn pictures_become_named_files() {
        // A 1×1 PNG.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYGD4DwABBAEAwS2OUAAAAABJRU5ErkJggg==";
        let turn = format!("test-{}", std::process::id());
        let tail = images_as_files(&turn, &[ImageAttachment { mime_type: "image/png".into(), data: png.into() }]).expect("a line naming the file");
        let path = tail.lines().last().expect("a path");
        assert!(path.ends_with("image-1.png"), "{path}");
        assert_eq!(&std::fs::read(path).expect("written")[1..4], b"PNG");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("beryl-attachments").join(&turn));
        assert!(images_as_files(&turn, &[]).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agents_error_says_what_went_wrong() {
        let err = |e: Value| rpc_error(&json!({ "id": 1, "error": e })).unwrap();
        assert_eq!(err(json!({ "code": -32603, "message": "Internal error", "data": { "details": "no program" } })), "no program");
        assert_eq!(err(json!({ "code": -32603, "message": "Internal error" })), "Internal error");
        assert_eq!(err(json!({ "code": 1, "message": "Sign in first", "data": "token expired" })), "Sign in first: token expired");
        assert_eq!(rpc_error(&json!({ "id": 1, "result": {} })), None);
    }

    #[test]
    fn the_bridge_goes_to_this_beryl_with_the_turns_token() {
        let m = McpInjection { url: "http://127.0.0.1:9/mcp".into(), bearer_token: "secret".into(), client_name: "codex".into() };
        let s = mcp_servers(Some(&m), false).unwrap();
        assert_eq!(s[0]["args"], json!(["mcp", "--url", "http://127.0.0.1:9/mcp", "--client", "codex"]));
        assert_eq!(s[0]["env"], json!([{ "name": "BERYL_MCP_TOKEN", "value": "secret" }]));
        assert!(super::super::acp::needs_bridge(&[("DISABLE_MCP_CONFIG_FILTERING".into(), "true".into())]));
        assert!(!super::super::acp::needs_bridge(&[]));
    }
}
