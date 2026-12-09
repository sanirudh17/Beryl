// SPDX-License-Identifier: AGPL-3.0-only
//! The coding agents Beryl works with (BUILD §6): detection on `PATH` and live model discovery
//! over ACP or each agent's own local protocol.
//!
//! Detection only looks for each command on `PATH`. Model discovery talks to installed CLIs using
//! their cached sign-in only; Beryl never asks for or sends provider credentials.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use specta::Type;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;

/// One supported agent, as Settings and the agent picker show it.
#[derive(Serialize, Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    /// The command Beryl starts it with.
    pub command: String,
    /// How the user signs in, in the agent's own tool.
    pub sign_in: String,
    /// Where the command was found, when it was.
    pub path: Option<String>,
    /// Whether it is signed in, judged by its own login file being there (never read); none when
    /// Beryl cannot tell.
    pub signed_in: Option<bool>,
}

/// One model advertised by an installed agent (over ACP or its native protocol).
#[derive(Serialize, Type, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
    pub id: String,
    pub label: String,
    pub default: bool,
    /// Reasoning effort levels the model takes, lowest first, as the agent names them
    /// (`none`, `minimal`, `low` … `max`); empty when it has no setting.
    pub efforts: Vec<String>,
    /// The level the agent uses when none is chosen, when it says.
    pub default_effort: Option<String>,
}

/// Live model discovery result for one agent.
#[derive(Serialize, Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AgentModels {
    pub agent_id: String,
    pub models: Vec<AgentModel>,
    /// Where the list came from: `acp`, `direct`, `cache`, or `none`.
    pub source: String,
    pub error: Option<String>,
}

const AGENTS: &[(&str, &str, &str, &str)] = &[
    (
        "claude",
        "Claude Code",
        "claude",
        "Your Claude login (claude, then /login)",
    ),
    (
        "codex",
        "Codex",
        "codex",
        "Your ChatGPT login (codex login)",
    ),
    (
        "opencode",
        "OpenCode",
        "opencode",
        "OpenCode's own provider logins",
    ),
    ("pi", "Pi", "pi", "Pi's own login"),
    (
        "grok",
        "Grok Build",
        "grok",
        "Your SuperGrok or X Premium+ login",
    ),
    (
        "antigravity",
        "Antigravity CLI",
        "agy",
        "Your Google login (agy acp --login)",
    ),
];

const CACHE_TTL: Duration = Duration::from_secs(120);
const PROBE_TIMEOUT: Duration = Duration::from_secs(18);

struct CachedEntry {
    fetched_at: Instant,
    result: AgentModels,
}

fn cache() -> &'static Mutex<HashMap<String, CachedEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Where `command` is on `PATH`, as the shell would find it.
pub fn which(command: &str) -> Option<PathBuf> {
    find_on_path(command, &std::env::var_os("PATH").unwrap_or_default(), &extensions())
}

/// The first file on `PATH` that runs as `command` (on Windows, with any of `PATHEXT`).
fn find_on_path(command: &str, path: &std::ffi::OsStr, exts: &[String]) -> Option<PathBuf> {
    std::env::split_paths(path).find_map(|dir| {
        exts.iter()
            .map(|e| dir.join(format!("{command}{e}")))
            .find(|p| is_file(p))
    })
}

fn is_file(p: &Path) -> bool {
    p.metadata().is_ok_and(|m| m.is_file())
}

fn extensions() -> Vec<String> {
    if cfg!(windows) {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        pathext
            .split(';')
            .filter(|e| !e.is_empty())
            .map(|e| e.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    }
}

/// Whether an agent is signed in: its own login file exists. Only the file's presence is
/// checked; its contents (tokens) are never read.
fn signed_in(id: &str, home: Option<&Path>) -> Option<bool> {
    let home = home?;
    let files: Vec<PathBuf> = match id {
        "claude" => vec![home.join(".claude").join(".credentials.json")],
        "codex" => vec![
            std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".codex")).join("auth.json"),
        ],
        "opencode" => vec![
            home.join(".local").join("share").join("opencode").join("auth.json"),
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("opencode").join("auth.json"),
        ],
        "pi" => vec![home.join(".pi").join("agent").join("auth.json")],
        _ => return None,
    };
    // Claude Code on some setups keeps its login in the system keychain instead of a file.
    if id == "claude" && !files.iter().any(|f| is_file(f)) {
        return None;
    }
    Some(files.iter().any(|f| is_file(f)))
}

pub fn detect() -> Vec<AgentInfo> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let exts = extensions();
    AGENTS
        .iter()
        .map(|(id, name, command, sign_in)| AgentInfo {
            id: (*id).into(),
            name: (*name).into(),
            command: (*command).into(),
            sign_in: (*sign_in).into(),
            path: find_on_path(command, &path, &exts).map(|p| p.display().to_string()),
            signed_in: signed_in(id, home.as_deref()),
        })
        .collect()
}

/// The supported agents and which are installed on this computer.
#[tauri::command]
#[specta::specta]
pub async fn agents_detect() -> Vec<AgentInfo> {
    tauri::async_runtime::spawn_blocking(detect)
        .await
        .unwrap_or_default()
}

/// Discover live models for one agent or all installed agents.
#[tauri::command]
#[specta::specta]
pub async fn agents_models(agent_id: Option<String>, force: Option<bool>) -> Vec<AgentModels> {
    let force = force.unwrap_or(false);
    let installed: Vec<AgentInfo> = tauri::async_runtime::spawn_blocking(detect)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.path.is_some())
        .filter(|a| agent_id.as_deref().is_none_or(|wanted| wanted == a.id))
        .collect();

    let mut handles = Vec::with_capacity(installed.len());
    for info in installed {
        handles.push(tokio::spawn(async move { discover_one(info, force).await }));
    }

    let mut results = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(entry) = h.await {
            results.push(entry);
        }
    }
    results
}

async fn discover_one(info: AgentInfo, force: bool) -> AgentModels {
    if !force {
        let guard = cache().lock().await;
        if let Some(entry) = guard.get(&info.id)
            && entry.fetched_at.elapsed() < CACHE_TTL
        {
            let mut cached = entry.result.clone();
            if !cached.models.is_empty() {
                cached.source = "cache".into();
            }
            return cached;
        }
    }

    let Some(exe) = info.path.as_deref() else {
        return AgentModels {
            agent_id: info.id,
            models: Vec::new(),
            source: "none".into(),
            error: Some("Not installed".into()),
        };
    };

    let res = match info.id.as_str() {
        "antigravity" => probe_acp(&info.id, exe, &["acp"]).await,
        "opencode" => {
            let acp = probe_acp(&info.id, exe, &["acp"]).await;
            if !acp.models.is_empty() {
                acp
            } else {
                probe_opencode_cli(&info.id, exe).await
            }
        }
        "grok" => probe_acp(&info.id, exe, &["--no-auto-update", "agent", "stdio"]).await,
        "codex" => probe_codex(&info.id, exe).await,
        "claude" => probe_claude(&info.id, exe).await,
        "pi" => probe_pi(&info.id, exe).await,
        _ => AgentModels {
            agent_id: info.id.clone(),
            models: Vec::new(),
            source: "none".into(),
            error: None,
        },
    };

    if !res.models.is_empty() {
        let mut guard = cache().lock().await;
        guard.insert(
            info.id.clone(),
            CachedEntry {
                fetched_at: Instant::now(),
                result: res.clone(),
            },
        );
    }
    res
}

fn spawn_hidden(exe: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Probe an ACP-speaking agent via `initialize` (+ cached-login auth if needed) + `session/new`.
async fn probe_acp(agent_id: &str, exe: &str, args: &[&str]) -> AgentModels {
    let probe = async {
        let mut child = spawn_hidden(exe, args)
            .spawn()
            .map_err(|e| format!("failed to launch {exe}: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut lines = BufReader::new(stdout).lines();

        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": 1,
                "clientInfo": { "name": "beryl", "version": env!("CARGO_PKG_VERSION") },
                "clientCapabilities": {}
            }
        });
        write_json_line(&mut stdin, &init_req).await?;
        let init_res = read_rpc_response(&mut lines, 1).await?;

        // If the agent advertises auth methods, authenticate only with cached-login methods.
        for method_id in cached_auth_methods(&init_res) {
            let auth_req = json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "authenticate",
                "params": { "methodId": method_id }
            });
            write_json_line(&mut stdin, &auth_req).await?;
            if read_rpc_response(&mut lines, 2).await.is_ok() {
                break;
            }
        }

        let cwd = std::env::temp_dir().display().to_string();
        let new_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "session/new",
            "params": { "cwd": cwd, "mcpServers": [] }
        });
        write_json_line(&mut stdin, &new_req).await?;
        let session_res = read_rpc_response(&mut lines, 3).await?;

        let mut models = parse_acp_session_models(&session_res);

        // Effort levels differ by model (OpenCode: DeepSeek low/high/max, a Gemini off/high/max,
        // some none), and an ACP agent reports them for the chosen model only: choose each model
        // in turn and read its levels back. Within a budget, so a slow agent still lists models.
        let session_id = session_res.get("sessionId").and_then(Value::as_str).map(str::to_owned);
        let has_model_select = acp_option(&session_res, "model").is_some();
        if let (Some(sid), true) = (session_id, has_model_select) {
            let started = std::time::Instant::now();
            for (i, m) in models.iter_mut().enumerate() {
                if started.elapsed() > ACP_EFFORT_BUDGET {
                    break;
                }
                let id = 100 + i as u64;
                let req = json!({
                    "jsonrpc": "2.0", "id": id, "method": "session/set_config_option",
                    "params": { "sessionId": sid, "configId": "model", "value": m.id }
                });
                write_json_line(&mut stdin, &req).await?;
                let Ok(res) = read_rpc_response(&mut lines, id).await else {
                    continue;
                };
                let (efforts, default_effort) = acp_efforts(&res);
                m.efforts = efforts;
                m.default_effort = default_effort;
            }
        }
        let _ = child.kill().await;
        Ok::<Vec<AgentModel>, String>(models)
    };

    match tokio::time::timeout(PROBE_TIMEOUT, probe).await {
        Ok(Ok(models)) => AgentModels {
            agent_id: agent_id.into(),
            models,
            source: "acp".into(),
            error: None,
        },
        Ok(Err(err)) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some(err),
        },
        Err(_) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some("ACP model probe timed out".into()),
        },
    }
}

/// Probe Codex via `codex app-server` JSON-RPC (`initialize` + `initialized` + `model/list`).
async fn probe_codex(agent_id: &str, exe: &str) -> AgentModels {
    let probe = async {
        let mut child = spawn_hidden(exe, &["app-server"])
            .spawn()
            .map_err(|e| format!("failed to launch codex: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut lines = BufReader::new(stdout).lines();

        let init = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "clientInfo": { "name": "beryl", "title": "Beryl", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": { "experimentalApi": true }
            }
        });
        write_json_line(&mut stdin, &init).await?;
        let _ = read_rpc_response(&mut lines, 1).await?;

        let initialized = json!({ "jsonrpc": "2.0", "method": "initialized" });
        write_json_line(&mut stdin, &initialized).await?;

        let list = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "model/list",
            "params": { "limit": 50, "includeHidden": false }
        });
        write_json_line(&mut stdin, &list).await?;
        let page = read_rpc_response(&mut lines, 2).await?;

        let _ = child.kill().await;
        Ok::<Vec<AgentModel>, String>(parse_codex_models(&page))
    };

    match tokio::time::timeout(PROBE_TIMEOUT, probe).await {
        Ok(Ok(models)) => AgentModels {
            agent_id: agent_id.into(),
            models,
            source: "direct".into(),
            error: None,
        },
        Ok(Err(err)) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some(err),
        },
        Err(_) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some("Codex model probe timed out".into()),
        },
    }
}

/// Probe Claude Code via its stream-json `control_request` `initialize` handshake.
async fn probe_claude(agent_id: &str, exe: &str) -> AgentModels {
    let probe = async {
        let mut cmd = spawn_hidden(
            exe,
            &[
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--settings",
                r#"{"disableAllHooks":true}"#,
            ],
        );
        cmd.env("CLAUDE_CODE_AUTO_CONNECT_IDE", "0")
            .env("CLAUDE_CODE_IDE_SKIP_AUTO_INSTALL", "1");
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to launch claude: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut lines = BufReader::new(stdout).lines();

        const PROBE_ID: &str = "beryl-model-probe";
        let req = json!({
            "type": "control_request",
            "request_id": PROBE_ID,
            "request": { "subtype": "initialize" }
        });
        write_json_line(&mut stdin, &req).await?;

        let mut models = Vec::new();
        while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
            let Ok(frame) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if frame.get("type").and_then(Value::as_str) != Some("control_response") {
                continue;
            }
            let resp = frame.get("response").unwrap_or(&Value::Null);
            if resp.get("request_id").and_then(Value::as_str) != Some(PROBE_ID) {
                continue;
            }
            models = parse_claude_init_models(resp);
            break;
        }
        let _ = child.kill().await;
        Ok::<Vec<AgentModel>, String>(models)
    };

    match tokio::time::timeout(PROBE_TIMEOUT, probe).await {
        Ok(Ok(models)) if !models.is_empty() => AgentModels {
            agent_id: agent_id.into(),
            models,
            source: "direct".into(),
            error: None,
        },
        Ok(Ok(_)) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some("Claude Code returned no models".into()),
        },
        Ok(Err(err)) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some(err),
        },
        Err(_) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some("Claude model probe timed out".into()),
        },
    }
}

/// Fallback for OpenCode when `opencode acp` does not answer in time: `opencode models`.
async fn probe_opencode_cli(agent_id: &str, exe: &str) -> AgentModels {
    let probe = async {
        let out = spawn_hidden(exe, &["models"])
            .output()
            .await
            .map_err(|e| format!("failed to run opencode models: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        Ok::<Vec<AgentModel>, String>(parse_opencode_cli_models(&text))
    };
    match tokio::time::timeout(Duration::from_secs(12), probe).await {
        Ok(Ok(models)) => AgentModels {
            agent_id: agent_id.into(),
            models,
            source: "direct".into(),
            error: None,
        },
        Ok(Err(err)) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some(err),
        },
        Err(_) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some("OpenCode model probe timed out".into()),
        },
    }
}

/// Probe Pi via `pi --mode rpc --no-themes` JSONL `get_available_models`.
async fn probe_pi(agent_id: &str, exe: &str) -> AgentModels {
    let probe = async {
        let mut child = spawn_hidden(exe, &["--mode", "rpc", "--no-themes"])
            .spawn()
            .map_err(|e| format!("failed to launch pi: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut lines = BufReader::new(stdout).lines();

        write_json_line(&mut stdin, &json!({ "type": "get_available_models" })).await?;
        let mut models = Vec::new();
        while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if v.get("type").and_then(Value::as_str) == Some("response")
                && v.get("command").and_then(Value::as_str) == Some("get_available_models")
            {
                models = parse_pi_models(&v);
                break;
            }
        }
        let _ = child.kill().await;
        Ok::<Vec<AgentModel>, String>(models)
    };
    match tokio::time::timeout(PROBE_TIMEOUT, probe).await {
        Ok(Ok(models)) => AgentModels {
            agent_id: agent_id.into(),
            models,
            source: "direct".into(),
            error: None,
        },
        Ok(Err(err)) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some(err),
        },
        Err(_) => AgentModels {
            agent_id: agent_id.into(),
            models: Vec::new(),
            source: "none".into(),
            error: Some("Pi model probe timed out".into()),
        },
    }
}

async fn write_json_line(
    stdin: &mut tokio::process::ChildStdin,
    value: &Value,
) -> Result<(), String> {
    let mut line = value.to_string();
    line.push('\n');
    stdin
        .write_all(line.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    stdin.flush().await.map_err(|e| e.to_string())
}

async fn read_rpc_response(
    lines: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    id: u64,
) -> Result<Value, String> {
    while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if v.get("id").and_then(Value::as_u64) != Some(id) {
            continue;
        }
        if let Some(err) = v.get("error") {
            let msg = err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("JSON-RPC error");
            return Err(msg.to_owned());
        }
        return Ok(v.get("result").cloned().unwrap_or(Value::Null));
    }
    Err("process closed stdout before answering".into())
}

/// Choose only cached-login authentication methods when an ACP server lists authMethods.
pub(crate) fn cached_auth_methods(init_result: &Value) -> Vec<String> {
    // Only a stored token (Grok `cached_token`). Methods named "login" or "oauth" start an
    // interactive sign-in (OpenCode runs `opencode auth login`, Antigravity opens Google), and a
    // method that wants a provider key is never used.
    init_result
        .get("authMethods")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("id").and_then(Value::as_str))
        .filter(|id| id.to_ascii_lowercase().contains("cached"))
        .map(str::to_owned)
        .collect()
}

/// Parse models from an ACP `session/new` response (`models.availableModels` and/or `configOptions`).
pub(crate) fn parse_acp_session_models(session: &Value) -> Vec<AgentModel> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // A `model` select lists each model once; `availableModels` may repeat it per effort
    // ("Gemini 4 Neon (High)"), so the select wins when both exist.
    let options = session.get("configOptions").and_then(Value::as_array);
    if let Some(opts) = options {
        for opt in opts {
            let is_model = opt.get("category").and_then(Value::as_str) == Some("model")
                || opt.get("id").and_then(Value::as_str) == Some("model");
            if !is_model {
                continue;
            }
            let current = opt.get("currentValue").and_then(Value::as_str);
            for c in opt
                .get("options")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(group) = c.get("options").and_then(Value::as_array) {
                    for item in group {
                        push_acp_choice(item, current, &mut seen, &mut out);
                    }
                } else {
                    push_acp_choice(c, current, &mut seen, &mut out);
                }
            }
        }
    }

    if out.is_empty()
        && let Some(models_obj) = session.get("models")
    {
        let current = models_obj.get("currentModelId").and_then(Value::as_str);
        if let Some(arr) = models_obj.get("availableModels").and_then(Value::as_array) {
            for m in arr {
                let Some(id) = m.get("modelId").and_then(Value::as_str) else {
                    continue;
                };
                if id.is_empty() || !seen.insert(id.to_owned()) {
                    continue;
                }
                let label = m
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(id)
                    .to_owned();
                out.push(AgentModel {
                    id: id.to_owned(),
                    label,
                    default: current == Some(id),
                    ..Default::default()
                });
            }
        }
    }

    // Until each model is asked (see `probe_acp`), the effort select describes the current model.
    let (levels, current) = acp_efforts(session);
    for m in &mut out {
        m.efforts.clone_from(&levels);
        m.default_effort.clone_from(&current);
    }

    ensure_one_default(&mut out);
    out
}

/// How long discovery spends asking an ACP agent for each model's effort levels.
const ACP_EFFORT_BUDGET: Duration = Duration::from_secs(9);

/// An ACP config option by category (or id), from a `session/new` or `set_config_option` result.
fn acp_option<'a>(res: &'a Value, category: &str) -> Option<&'a Value> {
    res.get("configOptions")?.as_array()?.iter().find(|o| {
        o.get("category").and_then(Value::as_str) == Some(category)
            || o.get("id").and_then(Value::as_str) == Some(category)
    })
}

/// The effort levels in an ACP result's `thought_level` select, lowest first, and the current one.
/// `default` is the agent's own choice, not a level, so it is left out.
pub(crate) fn acp_efforts(res: &Value) -> (Vec<String>, Option<String>) {
    let Some(opt) = acp_option(res, "thought_level") else {
        return (Vec::new(), None);
    };
    let levels = opt
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("value").and_then(Value::as_str))
        .filter(|v| *v != "default")
        .map(str::to_owned)
        .collect();
    let current = opt
        .get("currentValue")
        .and_then(Value::as_str)
        .filter(|v| *v != "default")
        .map(str::to_owned);
    (levels, current)
}

fn push_acp_choice(
    item: &Value,
    current: Option<&str>,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<AgentModel>,
) {
    let Some(id) = item.get("value").and_then(Value::as_str) else {
        return;
    };
    if id.is_empty() || !seen.insert(id.to_owned()) {
        return;
    }
    let label = item
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(id)
        .to_owned();
    out.push(AgentModel {
        id: id.to_owned(),
        label,
        default: current == Some(id),
        ..Default::default()
    });
}

pub(crate) fn parse_codex_models(page: &Value) -> Vec<AgentModel> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let Some(items) = page.get("data").and_then(Value::as_array) else {
        return out;
    };
    for m in items {
        if m.get("hidden").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(id) = m
            .get("id")
            .or_else(|| m.get("model"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        if id.is_empty() || !seen.insert(id.to_owned()) {
            continue;
        }
        let label = m
            .get("displayName")
            .or_else(|| m.get("name"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .to_owned();
        let default = m.get("isDefault").and_then(Value::as_bool).unwrap_or(false);
        let efforts = m
            .get("supportedReasoningEfforts")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|e| e.get("reasoningEffort").or(Some(e)).and_then(Value::as_str))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let default_effort = m
            .get("defaultReasoningEffort")
            .and_then(Value::as_str)
            .map(str::to_owned);
        out.push(AgentModel {
            id: id.to_owned(),
            label,
            default,
            efforts,
            default_effort,
        });
    }
    ensure_one_default(&mut out);
    out
}

pub(crate) fn parse_claude_init_models(resp: &Value) -> Vec<AgentModel> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let payload = resp.get("response").unwrap_or(resp);
    let Some(arr) = payload
        .get("models")
        .or_else(|| payload.get("availableModels"))
        .and_then(Value::as_array)
    else {
        return out;
    };
    for (idx, m) in arr.iter().enumerate() {
        let Some(id) = m
            .get("value")
            .or_else(|| m.get("id"))
            .or_else(|| m.get("model"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        if id.is_empty() || id == "default" || !seen.insert(id.to_owned()) {
            continue;
        }
        let label = m
            .get("displayName")
            .or_else(|| m.get("label"))
            .or_else(|| m.get("name"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .to_owned();
        let default = m
            .get("isDefault")
            .or_else(|| m.get("default"))
            .and_then(Value::as_bool)
            .unwrap_or(idx == 0);
        let efforts = m
            .get("supportedEffortLevels")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        out.push(AgentModel {
            id: id.to_owned(),
            label,
            default,
            efforts,
            default_effort: None,
        });
    }
    ensure_one_default(&mut out);
    out
}

pub(crate) fn parse_opencode_cli_models(text: &str) -> Vec<AgentModel> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in text.lines() {
        let id = line.trim();
        if id.is_empty() || id.contains(' ') || !id.contains('/') {
            continue;
        }
        if !seen.insert(id.to_owned()) {
            continue;
        }
        let label = id.split('/').next_back().unwrap_or(id).to_owned();
        out.push(AgentModel {
            id: id.to_owned(),
            label,
            default: out.is_empty(),
            ..Default::default()
        });
    }
    out
}

pub(crate) fn parse_pi_models(resp: &Value) -> Vec<AgentModel> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let Some(arr) = resp
        .get("data")
        .and_then(|d| d.get("models"))
        .and_then(Value::as_array)
    else {
        return out;
    };
    for m in arr {
        let Some(id) = m.get("id").and_then(Value::as_str) else {
            continue;
        };
        if id.is_empty() || !seen.insert(id.to_owned()) {
            continue;
        }
        let label = m
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .to_owned();
        out.push(AgentModel {
            id: id.to_owned(),
            label,
            default: out.is_empty(),
            ..Default::default()
        });
    }
    out
}

fn ensure_one_default(models: &mut [AgentModel]) {
    if !models.is_empty() && !models.iter().any(|m| m.default) {
        models[0].default = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_command_on_path() {
        let dir = std::env::temp_dir().join(format!("beryl-agents-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ext = if cfg!(windows) { ".cmd" } else { "" };
        std::fs::write(dir.join(format!("agy{ext}")), "").unwrap();
        let path = std::env::join_paths([dir.clone()]).unwrap();
        let exts = vec![ext.to_owned()];
        assert!(find_on_path("agy", &path, &exts).is_some());
        assert!(find_on_path("claude", &path, &exts).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_the_six_agents() {
        let names: Vec<_> = detect().into_iter().map(|a| a.name).collect();
        assert_eq!(
            names,
            [
                "Claude Code",
                "Codex",
                "OpenCode",
                "Pi",
                "Grok Build",
                "Antigravity CLI"
            ]
        );
    }

    #[test]
    fn parses_acp_available_models_and_config_options() {
        let resp = json!({
            "models": {
                "currentModelId": "gemini-4-neon",
                "availableModels": [
                    { "modelId": "gemini-4-neon", "name": "Gemini 4 Neon" },
                    { "modelId": "gemini-4-flash", "name": "Gemini 4 Flash" }
                ]
            }
        });
        let models = parse_acp_session_models(&resp);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].label, "Gemini 4 Neon");
        assert!(models[0].default);

        let cfg = json!({
            "configOptions": [{
                "id": "model",
                "category": "model",
                "currentValue": "m2",
                "options": [
                    { "value": "m1", "name": "Model One" },
                    { "value": "m2", "name": "Model Two" }
                ]
            }]
        });
        let models = parse_acp_session_models(&cfg);
        assert_eq!(models.len(), 2);
        assert!(!models[0].default);
        assert!(models[1].default);
    }

    #[test]
    fn parses_codex_and_claude_models() {
        let codex = json!({
            "data": [
                { "id": "gpt-5.4", "displayName": "GPT-5.4", "isDefault": true },
                { "id": "hidden-m", "displayName": "Hidden", "hidden": true }
            ]
        });
        let cm = parse_codex_models(&codex);
        assert_eq!(cm.len(), 1);
        assert_eq!(cm[0].label, "GPT-5.4");

        let claude = json!({
            "response": {
                "models": [
                    { "value": "default", "displayName": "Default" },
                    { "value": "claude-opus-4-6", "displayName": "Claude Opus 4.6" },
                    { "value": "claude-sonnet-4-6", "displayName": "Claude Sonnet 4.6" }
                ]
            }
        });
        let cl = parse_claude_init_models(&claude);
        assert_eq!(cl.len(), 2);
        assert_eq!(cl[0].label, "Claude Opus 4.6");
        assert!(cl[0].default);
    }

    #[test]
    fn reads_effort_levels_each_agent_reports() {
        // ACP (Antigravity): one entry per model from the `model` select, not per effort, and the
        // `thought_level` select's levels on each model.
        let acp = serde_json::json!({
            "models": { "availableModels": [
                { "modelId": "neon-high", "name": "Neon (High)" },
                { "modelId": "neon-low", "name": "Neon (Low)" }
            ], "currentModelId": "neon-high" },
            "configOptions": [
                { "id": "model", "category": "model", "currentValue": "neon",
                  "options": [{ "value": "neon", "name": "Neon" }, { "value": "carbon", "name": "Carbon" }] },
                { "id": "thought_level", "category": "thought_level", "currentValue": "high",
                  "options": [{ "value": "low" }, { "value": "high" }, { "value": "default" }] }
            ]
        });
        let m = super::parse_acp_session_models(&acp);
        assert_eq!(
            m.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
            ["neon", "carbon"]
        );
        assert_eq!(m[0].efforts, ["low", "high"]);
        assert_eq!(m[0].default_effort.as_deref(), Some("high"));

        let codex = serde_json::json!({ "data": [{ "id": "luna", "displayName": "Luna",
            "supportedReasoningEfforts": [{ "reasoningEffort": "none" }, { "reasoningEffort": "low" }],
            "defaultReasoningEffort": "low", "isDefault": true }] });
        let c = super::parse_codex_models(&codex);
        assert_eq!(c[0].efforts, ["none", "low"]);
        assert_eq!(c[0].default_effort.as_deref(), Some("low"));

        let claude = serde_json::json!({ "models": [
            { "value": "opus", "displayName": "Opus", "supportedEffortLevels": ["low", "max"] },
            { "value": "haiku", "displayName": "Haiku" }
        ] });
        let cl = super::parse_claude_init_models(&claude);
        assert_eq!(cl[0].efforts, ["low", "max"]);
        assert!(cl[1].efforts.is_empty());
    }
}
