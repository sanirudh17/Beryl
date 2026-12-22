// SPDX-License-Identifier: AGPL-3.0-only
//! Direct-mode CLI and ACP adapters for Beryl's six supported coding agents (BUILD §6, D-012).
//!
//! All adapters rely strictly on each agent's cached login and inject Beryl's local loopback MCP
//! endpoint (`http://127.0.0.1:<port>/mcp` + per-session Bearer token) automatically so agents
//! can inspect and edit frames directly on the canvas.

use std::path::PathBuf;

use serde_json::{Value, json};
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct McpInjection {
    pub url: String,
    pub bearer_token: String,
    pub client_name: String,
}

#[derive(Debug, Clone)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub stdin_prompt: Option<String>,
    pub temp_files: Vec<PathBuf>,
    pub mode: StreamMode,
    /// ACP session options to set before the prompt (`model`, the effort select), in order.
    pub acp_config: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamMode {
    ClaudeStreamJson,
    CodexJsonl,
    OpenCodeJsonl,
    PiJsonl,
    AcpRpc,
}

/// Normalized event emitted while parsing one line from an agent's stdout stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedEvent {
    SessionId(String),
    TextDelta(String),
    ThoughtDelta(String),
    ToolUse {
        id: String,
        name: String,
        summary: String,
    },
    ToolResult {
        id: String,
        ok: bool,
        summary: String,
    },
    /// The agent's plan, whole each time (BUILD §6: plans as checklists).
    Plan(Vec<PlanEntry>),
    Error(String),
}

/// One step of an agent's plan.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanEntry {
    pub content: String,
    /// `pending`, `in_progress` or `completed`.
    pub status: String,
}

/// A plan from a todo list in any of the shapes agents use: ACP `entries` (`content`, `status`),
/// Claude and OpenCode todo tools (`todos`: `content`, `status`), Codex `items` (`text`, `completed`).
fn plan_from(list: &Value) -> Option<Vec<PlanEntry>> {
    let items = list.as_array()?;
    let plan: Vec<PlanEntry> = items
        .iter()
        .filter_map(|e| {
            let content = e
                .get("content")
                .or_else(|| e.get("text"))
                .and_then(Value::as_str)?
                .trim();
            let status = match (
                e.get("status").and_then(Value::as_str),
                e.get("completed").and_then(Value::as_bool),
            ) {
                (Some("completed" | "done"), _) | (None, Some(true)) => "completed",
                (Some("in_progress" | "active"), _) => "in_progress",
                _ => "pending",
            };
            (!content.is_empty()).then(|| PlanEntry {
                content: content.chars().take(200).collect(),
                status: status.into(),
            })
        })
        .take(30)
        .collect();
    (!plan.is_empty()).then_some(plan)
}

/// A todo tool's input carries the whole plan; agents name it `TodoWrite` or `todowrite`.
fn plan_from_tool(name: &str, input: Option<&Value>) -> Option<Vec<PlanEntry>> {
    if !name.eq_ignore_ascii_case("todowrite") {
        return None;
    }
    plan_from(input?.get("todos")?)
}

/// Resolves the command line, environment, and temp MCP config for running one turn.
#[allow(clippy::too_many_arguments)]
pub fn build_launch(
    agent_id: &str,
    exe_path: &str,
    model_id: Option<&str>,
    effort: Option<&str>,
    prompt: &str,
    resume_id: Option<&str>,
    mcp: Option<&McpInjection>,
    access: &str,
) -> Result<LaunchSpec, String> {
    let model = model_id.map(str::trim).filter(|m| !m.is_empty());
    // Effort names are short words (`low`, `xhigh`); anything else is ignored.
    let effort = effort.map(str::trim).filter(|e| {
        !e.is_empty()
            && e.len() <= 16
            && e.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    });
    let resume = resume_id.map(str::trim).filter(|r| !r.is_empty());

    match agent_id {
        "claude" => {
            let mut args = vec![
                "-p".into(),
                "--verbose".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--include-partial-messages".into(),
            ];
            // Access modes (BUILD §6) in a headless run, which cannot stop to ask: Beryl's tools
            // always run; Auto adds reads and searches; Full access runs everything. Anything
            // a mode leaves out is refused rather than asked.
            match access {
                "full" => args.extend(["--permission-mode".into(), "bypassPermissions".into()]),
                mode => {
                    let allowed = if mode == "auto" {
                        "mcp__beryl,Read,Grep,Glob,LS,WebSearch,WebFetch"
                    } else {
                        "mcp__beryl"
                    };
                    args.extend([
                        "--permission-mode".into(),
                        "default".into(),
                        "--allowedTools".into(),
                        allowed.into(),
                        "--disallowedTools".into(),
                        "Bash,Edit,Write,MultiEdit,NotebookEdit".into(),
                    ]);
                }
            }
            let mut temp_files = Vec::new();
            if let Some(m) = mcp {
                let cfg_path =
                    std::env::temp_dir().join(format!("beryl-mcp-{}.json", m.client_name));
                let cfg = json!({
                    "mcpServers": {
                        "beryl": {
                            "type": "http",
                            "url": m.url,
                            "headers": {
                                "Authorization": format!("Bearer {}", m.bearer_token)
                            }
                        }
                    }
                });
                std::fs::write(&cfg_path, cfg.to_string())
                    .map_err(|e| format!("write mcp config: {e}"))?;
                args.push("--mcp-config".into());
                args.push(cfg_path.display().to_string());
                temp_files.push(cfg_path);
            }
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.to_owned());
            }
            if let Some(e) = effort {
                args.push("--effort".into());
                args.push(e.to_owned());
            }
            if let Some(sid) = resume {
                args.push("--resume".into());
                args.push(sid.to_owned());
            }
            Ok(LaunchSpec {
                program: exe_path.to_owned(),
                args,
                env: vec![],
                stdin_prompt: Some(prompt.to_owned()),
                temp_files,
                acp_config: vec![],
                mode: StreamMode::ClaudeStreamJson,
            })
        }

        "codex" => {
            // The design changes through Beryl's tools, so every mode but Full access keeps the
            // file system read-only; `codex exec` never stops to ask.
            let sandbox = if access == "full" {
                "danger-full-access"
            } else {
                "read-only"
            };
            let mut args = vec![
                "exec".into(),
                "--json".into(),
                "--skip-git-repo-check".into(),
                "--sandbox".into(),
                sandbox.into(),
            ];
            let mut env = Vec::new();
            if let Some(m) = mcp {
                // Through the stdio bridge, as Connect AI sets Codex up: Codex merges this with a
                // `beryl` server in the user's own config, and refuses a URL beside a command.
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                // The token travels in the environment, not on the command line other processes can read.
                for (key, value) in [
                    ("command", json!(exe.display().to_string())),
                    ("args", json!(["mcp", "--url", m.url, "--client", m.client_name])),
                    ("env_vars", json!([super::super::mcp::shim::TOKEN_ENV])),
                    // Canvas work is allowed in every mode, and `codex exec` has nobody to ask: left
                    // to itself it refuses each write. This covers Beryl's server only.
                    ("default_tools_approval_mode", json!("approve")),
                ] {
                    args.push("-c".into());
                    args.push(format!("mcp_servers.beryl.{key}={value}"));
                }
                env.push((super::super::mcp::shim::TOKEN_ENV.into(), m.bearer_token.clone()));
            }
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.to_owned());
            }
            if let Some(e) = effort {
                args.push("-c".into());
                args.push(format!("model_reasoning_effort={e}"));
            }
            args.push("-".into());
            Ok(LaunchSpec {
                program: exe_path.to_owned(),
                args,
                env,
                stdin_prompt: Some(prompt.to_owned()),
                temp_files: vec![],
                acp_config: vec![],
                mode: StreamMode::CodexJsonl,
            })
        }

        "opencode" => {
            let mut args = vec!["run".into(), "--format".into(), "json".into()];
            if let Some(m) = model {
                args.push("--model".into());
                // OpenCode names an effort as a model variant: `provider/model#high`.
                args.push(match effort {
                    Some(e) => format!("{m}#{e}"),
                    None => m.to_owned(),
                });
            }
            args.push(prompt.to_owned());
            let mut env = Vec::new();
            // `opencode run` cannot ask, so what a mode does not allow is denied.
            let permission = match access {
                "full" => json!({ "edit": "allow", "bash": "allow", "webfetch": "allow" }),
                "auto" => json!({ "edit": "deny", "bash": "deny", "webfetch": "allow" }),
                _ => json!({ "edit": "deny", "bash": "deny", "webfetch": "deny" }),
            };
            if let Some(m) = mcp {
                let cfg = json!({
                    "permission": permission,
                    "mcp": {
                        "beryl": {
                            "type": "remote",
                            "url": m.url,
                            "headers": {
                                "Authorization": format!("Bearer {}", m.bearer_token)
                            },
                            "enabled": true
                        }
                    }
                });
                env.push(("OPENCODE_CONFIG_CONTENT".into(), cfg.to_string()));
            } else {
                env.push((
                    "OPENCODE_CONFIG_CONTENT".into(),
                    json!({ "permission": permission }).to_string(),
                ));
            }
            Ok(LaunchSpec {
                program: exe_path.to_owned(),
                args,
                env,
                stdin_prompt: None,
                temp_files: vec![],
                acp_config: vec![],
                mode: StreamMode::OpenCodeJsonl,
            })
        }

        "pi" => {
            let mut args = vec!["--mode".into(), "json".into(), "-p".into()];
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.to_owned());
            }
            let mut env = Vec::new();
            if let Some(m) = mcp {
                env.push(("BERYL_MCP_URL".into(), m.url.clone()));
                env.push(("BERYL_MCP_TOKEN".into(), m.bearer_token.clone()));
            }
            Ok(LaunchSpec {
                program: exe_path.to_owned(),
                args,
                env,
                stdin_prompt: Some(prompt.to_owned()),
                temp_files: vec![],
                acp_config: vec![],
                mode: StreamMode::PiJsonl,
            })
        }

        "grok" => {
            let mut args = vec!["-p".into(), "--output-format".into(), "stream-json".into()];
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.to_owned());
            }
            Ok(LaunchSpec {
                program: exe_path.to_owned(),
                args,
                env: vec![],
                stdin_prompt: Some(prompt.to_owned()),
                temp_files: vec![],
                acp_config: vec![],
                mode: StreamMode::ClaudeStreamJson,
            })
        }

        "antigravity" => {
            let mut acp_config = Vec::new();
            if let Some(m) = model {
                acp_config.push(("model".to_owned(), m.to_owned()));
            }
            if let Some(e) = effort {
                acp_config.push(("thought_level".to_owned(), e.to_owned()));
            }
            Ok(LaunchSpec {
                program: exe_path.to_owned(),
                args: vec!["acp".into()],
                env: vec![],
                stdin_prompt: Some(prompt.to_owned()),
                temp_files: vec![],
                mode: StreamMode::AcpRpc,
                acp_config,
            })
        }

        other => Err(format!("unsupported agent \"{other}\"")),
    }
}

/// Where an npm `.cmd` shim really points: its bundled `.exe`, or `node` plus a script. Running
/// that directly keeps prompts away from `cmd.exe`, which would read `"`, `&`, `|` and `%` in
/// them as shell syntax.
pub(crate) fn resolve_shim(shim: &std::path::Path) -> Option<(PathBuf, Vec<String>)> {
    let text = std::fs::read_to_string(shim).ok()?;
    let dir = shim.parent()?;
    let line = text
        .lines()
        .rev()
        .find(|l| l.contains("%dp0%") && l.contains("%*"))?;
    let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
    let expand = |q: &str| {
        let rel = q.replace("%dp0%", "").replace("%~dp0", "");
        dir.join(rel.trim_start_matches(['\\', '/']))
    };
    match quoted.as_slice() {
        // A script shim: "%_prog%" "%dp0%\node_modules\pkg\bin\cli.js" %*
        [prog, script, ..] if prog.contains("_prog") => {
            let local = dir.join("node.exe");
            let node = if local.is_file() {
                local
            } else {
                PathBuf::from("node")
            };
            let script = expand(script);
            script
                .is_file()
                .then(|| (node, vec![script.display().to_string()]))
        }
        // A binary shim: "%dp0%\node_modules\pkg\bin\cli.exe" %*
        [exe, ..] if exe.contains("dp0") => {
            let exe = expand(exe);
            exe.is_file().then(|| (exe, Vec::new()))
        }
        _ => None,
    }
}

/// Characters `cmd.exe` treats as syntax even inside quotes.
fn cmd_safe(arg: &str) -> bool {
    !arg.chars().any(|c| {
        matches!(
            c,
            '"' | '%' | '!' | '^' | '&' | '|' | '<' | '>' | '\r' | '\n'
        )
    })
}

/// Builds the command for one launch. A `.cmd`/`.bat` shim is resolved to the program it wraps;
/// only when that fails does it go through `cmd /C`, and then only with arguments `cmd` cannot
/// misread.
pub fn configure_command(spec: &LaunchSpec, cwd: &std::path::Path) -> Result<Command, String> {
    let lower = spec.program.to_ascii_lowercase();
    let mut cmd = if cfg!(windows) && (lower.ends_with(".cmd") || lower.ends_with(".bat")) {
        if let Some((program, lead)) = resolve_shim(std::path::Path::new(&spec.program)) {
            let mut c = Command::new(program);
            c.args(lead).args(&spec.args);
            c
        } else if spec.args.iter().all(|a| cmd_safe(a)) {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(&spec.program).args(&spec.args);
            c
        } else {
            return Err(format!(
                "{} could not be started safely: reinstall the agent so Beryl can find its program",
                spec.program
            ));
        }
    } else {
        let mut c = Command::new(&spec.program);
        c.args(&spec.args);
        c
    };
    cmd.current_dir(cwd);
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    Ok(cmd)
}

/// Parses one NDJSON stdout line from a Direct-mode CLI into normalized events.
/// An ACP launch: the agent speaks ACP; model and effort are chosen as session options.
pub fn acp_spec(
    program: String,
    args: Vec<String>,
    model: Option<&str>,
    effort: Option<&str>,
    prompt: &str,
) -> LaunchSpec {
    let mut acp_config = Vec::new();
    if let Some(m) = model.map(str::trim).filter(|m| !m.is_empty()) {
        acp_config.push(("model".to_owned(), m.to_owned()));
    }
    if let Some(e) = effort.map(str::trim).filter(|e| !e.is_empty()) {
        acp_config.push(("thought_level".to_owned(), e.to_owned()));
    }
    LaunchSpec {
        program,
        args,
        env: vec![],
        stdin_prompt: Some(prompt.to_owned()),
        temp_files: vec![],
        mode: StreamMode::AcpRpc,
        acp_config,
    }
}

/// A tool call's name: the `name` the agent gave (OpenCode: `shell`, `glob`), else its title,
/// unless that is only its kind (`execute`, `other` …).
fn acp_tool_name(upd: &Value) -> Option<String> {
    if let Some(name) = upd
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        return Some(name.to_owned());
    }
    let title = upd.get("title").and_then(Value::as_str)?.trim();
    let kind = upd.get("kind").and_then(Value::as_str).unwrap_or("");
    let generic = [
        "execute", "other", "read", "edit", "search", "fetch", "think", "tool",
    ];
    (!title.is_empty() && title != kind && !generic.contains(&title)).then(|| title.to_owned())
}

/// A title that says more than the tool's name (`echo hi` for `shell`), as a fallback summary.
fn acp_title_summary(upd: &Value) -> String {
    let title = upd
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let name = upd.get("name").and_then(Value::as_str).unwrap_or("");
    let generic = [
        "execute", "other", "read", "edit", "search", "fetch", "think", "tool",
    ];
    if title.is_empty() || title == name || generic.contains(&title) {
        return String::new();
    }
    title.chars().take(140).collect()
}

/// A one-line summary of a tool call's input (`id=… name=…`), so a click can select the layer.
fn acp_tool_summary(upd: &Value) -> String {
    let Some(input) = upd.get("rawInput").and_then(Value::as_object) else {
        return String::new();
    };
    // A plain-words description the agent gave, if any; else the command, path or query;
    // else the short fields as `key=value`.
    let words = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            input
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(k))
                .and_then(|(_, v)| v.as_str())
                .map(|s| s.lines().next().unwrap_or("").trim().to_owned())
                .filter(|s| !s.is_empty())
        })
    };
    if let Some(s) = words(&["toolSummary", "description", "summary"]).or_else(|| {
        words(&[
            "command",
            "commandLine",
            "cmd",
            "path",
            "file_path",
            "filePath",
            "url",
            "query",
            "pattern",
            "code",
        ])
    }) {
        return s.chars().take(140).collect();
    }
    let mut parts = Vec::new();
    for (k, v) in input {
        let text = match v {
            Value::String(s) => s.lines().next().unwrap_or("").to_owned(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => continue,
        };
        parts.push(format!("{k}={}", text.chars().take(40).collect::<String>()));
    }
    parts.join(" ").chars().take(140).collect()
}

pub fn parse_line(mode: StreamMode, line: &str) -> Vec<ParsedEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return vec![];
    }
    let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
        return vec![];
    };
    match mode {
        StreamMode::ClaudeStreamJson => parse_claude(&v),
        StreamMode::CodexJsonl => parse_codex(&v),
        StreamMode::OpenCodeJsonl => parse_opencode(&v),
        StreamMode::PiJsonl => parse_pi(&v),
        StreamMode::AcpRpc => parse_acp(&v),
    }
}

fn summarize_input(input: &Value) -> String {
    if let Some(obj) = input.as_object() {
        let mut parts = Vec::new();
        for key in [
            "id", "frame", "parent", "name", "query", "selector", "topic",
        ] {
            if let Some(val) = obj.get(key).and_then(Value::as_str) {
                parts.push(format!(
                    "{key}={}",
                    val.chars().take(36).collect::<String>()
                ));
            }
        }
        if !parts.is_empty() {
            return parts.join(" · ");
        }
    }
    let raw = input.to_string();
    if raw == "{}" || raw == "null" {
        String::new()
    } else {
        raw.chars().take(72).collect()
    }
}

fn parse_claude(v: &Value) -> Vec<ParsedEvent> {
    let mut out = Vec::new();
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    if let Some(sid) = v.get("session_id").and_then(Value::as_str) {
        out.push(ParsedEvent::SessionId(sid.to_owned()));
    }
    match kind {
        "stream_event" => {
            if let Some(ev) = v.get("event") {
                let et = ev.get("type").and_then(Value::as_str).unwrap_or("");
                if et == "content_block_delta"
                    && let Some(delta) = ev.get("delta")
                {
                    let dt = delta.get("type").and_then(Value::as_str).unwrap_or("");
                    if dt == "text_delta"
                        && let Some(t) = delta.get("text").and_then(Value::as_str)
                    {
                        out.push(ParsedEvent::TextDelta(t.to_owned()));
                    } else if dt == "thinking_delta"
                        && let Some(t) = delta.get("thinking").and_then(Value::as_str)
                    {
                        out.push(ParsedEvent::ThoughtDelta(t.to_owned()));
                    }
                } else if et == "content_block_start"
                    && let Some(cb) = ev.get("content_block")
                    && cb.get("type").and_then(Value::as_str) == Some("tool_use")
                {
                    let id = cb
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("tool")
                        .to_owned();
                    let name = cb
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("tool")
                        .to_owned();
                    if !name.eq_ignore_ascii_case("todowrite") {
                        out.push(ParsedEvent::ToolUse {
                            id,
                            name,
                            summary: String::new(),
                        });
                    }
                }
            }
        }
        "assistant" => {
            if let Some(blocks) = v.pointer("/message/content").and_then(Value::as_array) {
                for b in blocks {
                    if b.get("type").and_then(Value::as_str) == Some("tool_use") {
                        let id = b
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("tool")
                            .to_owned();
                        let name = b
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("tool")
                            .to_owned();
                        if let Some(plan) = plan_from_tool(&name, b.get("input")) {
                            out.push(ParsedEvent::Plan(plan));
                            continue;
                        }
                        let summary = summarize_input(b.get("input").unwrap_or(&Value::Null));
                        out.push(ParsedEvent::ToolUse { id, name, summary });
                    }
                }
            }
        }
        "user" => {
            if let Some(blocks) = v.pointer("/message/content").and_then(Value::as_array) {
                for b in blocks {
                    if b.get("type").and_then(Value::as_str) == Some("tool_result") {
                        let id = b
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .unwrap_or("tool")
                            .to_owned();
                        let ok = !b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                        let summary = b
                            .get("content")
                            .and_then(Value::as_str)
                            .map(|s| s.chars().take(80).collect::<String>())
                            .unwrap_or_default();
                        out.push(ParsedEvent::ToolResult { id, ok, summary });
                    }
                }
            }
        }
        "result" if v.get("is_error").and_then(Value::as_bool).unwrap_or(false) => {
            let msg = v
                .get("result")
                .and_then(Value::as_str)
                .or_else(|| v.get("error").and_then(Value::as_str))
                .unwrap_or("Claude reported an error");
            out.push(ParsedEvent::Error(msg.to_owned()));
        }
        _ => {}
    }
    out
}

fn parse_codex(v: &Value) -> Vec<ParsedEvent> {
    let mut out = Vec::new();
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "thread.started" => {
            if let Some(tid) = v.get("thread_id").and_then(Value::as_str) {
                out.push(ParsedEvent::SessionId(tid.to_owned()));
            }
        }
        "item.started" | "item.updated" | "item.completed" => {
            if let Some(item) = v.get("item") {
                let it = item.get("type").and_then(Value::as_str).unwrap_or("");
                let id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("item")
                    .to_owned();
                match it {
                    "agent_message" if kind == "item.completed" => {
                        if let Some(text) = item.get("text").and_then(Value::as_str) {
                            out.push(ParsedEvent::TextDelta(text.to_owned()));
                        }
                    }
                    "reasoning" if kind == "item.completed" => {
                        if let Some(text) = item.get("text").and_then(Value::as_str) {
                            out.push(ParsedEvent::ThoughtDelta(text.to_owned()));
                        }
                    }
                    "todo_list" => {
                        if let Some(plan) = item.get("items").and_then(plan_from) {
                            out.push(ParsedEvent::Plan(plan));
                        }
                    }
                    "mcp_tool_call" | "command_execution" => {
                        let name = item
                            .get("tool")
                            .or_else(|| item.get("name"))
                            .and_then(Value::as_str)
                            .unwrap_or(it)
                            .to_owned();
                        if kind == "item.started" {
                            let summary =
                                summarize_input(item.get("arguments").unwrap_or(&Value::Null));
                            out.push(ParsedEvent::ToolUse { id, name, summary });
                        } else if kind == "item.completed" {
                            let ok = item.get("status").and_then(Value::as_str) != Some("failed");
                            out.push(ParsedEvent::ToolResult {
                                id,
                                ok,
                                summary: name,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        "turn.failed" | "error" => {
            let msg = v
                .pointer("/error/message")
                .or_else(|| v.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("Codex turn failed");
            out.push(ParsedEvent::Error(msg.to_owned()));
        }
        _ => {}
    }
    out
}

fn parse_opencode(v: &Value) -> Vec<ParsedEvent> {
    let mut out = Vec::new();
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    if let Some(sid) = v.get("sessionID").and_then(Value::as_str) {
        out.push(ParsedEvent::SessionId(sid.to_owned()));
    }
    match kind {
        "text" => {
            if let Some(t) = v
                .pointer("/part/text")
                .or_else(|| v.get("text"))
                .and_then(Value::as_str)
            {
                out.push(ParsedEvent::TextDelta(t.to_owned()));
            }
        }
        "reasoning" => {
            if let Some(t) = v
                .pointer("/part/text")
                .or_else(|| v.get("text"))
                .and_then(Value::as_str)
            {
                out.push(ParsedEvent::ThoughtDelta(t.to_owned()));
            }
        }
        "tool_use" => {
            let id = v
                .pointer("/part/callID")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_owned();
            let name = v
                .pointer("/part/tool")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_owned();
            if let Some(plan) = plan_from_tool(&name, v.pointer("/part/state/input")) {
                out.push(ParsedEvent::Plan(plan));
                return out;
            }
            let summary = summarize_input(v.pointer("/part/state/input").unwrap_or(&Value::Null));
            out.push(ParsedEvent::ToolUse {
                id: id.clone(),
                name,
                summary,
            });
            if let Some(status) = v.pointer("/part/state/status").and_then(Value::as_str)
                && matches!(status, "completed" | "error")
            {
                out.push(ParsedEvent::ToolResult {
                    id,
                    ok: status == "completed",
                    summary: String::new(),
                });
            }
        }
        "error" => {
            let msg = v
                .pointer("/error/data/message")
                .or_else(|| v.pointer("/error/message"))
                .and_then(Value::as_str)
                .unwrap_or("OpenCode error");
            out.push(ParsedEvent::Error(msg.to_owned()));
        }
        _ => {}
    }
    out
}

fn parse_pi(v: &Value) -> Vec<ParsedEvent> {
    let mut out = Vec::new();
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "message_update" => {
            if let Some(ev) = v.get("assistantMessageEvent") {
                let et = ev.get("type").and_then(Value::as_str).unwrap_or("");
                if et == "text_delta"
                    && let Some(t) = ev.get("delta").and_then(Value::as_str)
                {
                    out.push(ParsedEvent::TextDelta(t.to_owned()));
                } else if et == "thinking_delta"
                    && let Some(t) = ev.get("delta").and_then(Value::as_str)
                {
                    out.push(ParsedEvent::ThoughtDelta(t.to_owned()));
                }
            }
        }
        "tool_execution_start" => {
            let id = v
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_owned();
            let name = v
                .get("toolName")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_owned();
            let summary = summarize_input(v.get("args").unwrap_or(&Value::Null));
            out.push(ParsedEvent::ToolUse { id, name, summary });
        }
        "tool_execution_end" => {
            let id = v
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_owned();
            let ok = !v.get("isError").and_then(Value::as_bool).unwrap_or(false);
            out.push(ParsedEvent::ToolResult {
                id,
                ok,
                summary: String::new(),
            });
        }
        _ => {}
    }
    out
}

fn parse_acp(v: &Value) -> Vec<ParsedEvent> {
    let mut out = Vec::new();
    if v.get("method").and_then(Value::as_str) != Some("session/update") {
        return out;
    }
    let Some(upd) = v.pointer("/params/update") else {
        return out;
    };
    let kind = upd
        .get("sessionUpdate")
        .and_then(Value::as_str)
        .unwrap_or("");
    match kind {
        "agent_message_chunk" => {
            if let Some(t) = upd.pointer("/content/text").and_then(Value::as_str) {
                out.push(ParsedEvent::TextDelta(t.to_owned()));
            }
        }
        "agent_thought_chunk" => {
            if let Some(t) = upd.pointer("/content/text").and_then(Value::as_str) {
                out.push(ParsedEvent::ThoughtDelta(t.to_owned()));
            }
        }
        "plan" => {
            if let Some(plan) = upd.get("entries").and_then(plan_from) {
                out.push(ParsedEvent::Plan(plan));
            }
        }
        "tool_call" => {
            let id = upd
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_owned();
            let kind = upd
                .get("kind")
                .and_then(Value::as_str)
                .filter(|k| *k != "other");
            let mut summary = acp_tool_summary(upd);
            if summary.is_empty() {
                summary = acp_title_summary(upd);
            }
            out.push(ParsedEvent::ToolUse {
                id,
                name: acp_tool_name(upd)
                    .or_else(|| kind.map(str::to_owned))
                    .unwrap_or_else(|| "tool".into()),
                summary,
            });
        }
        "tool_call_update" => {
            let id = upd
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_owned();
            // Agents often name the tool and fill its input only in a later update. An empty name
            // keeps the one the row already has; the dock merges the two.
            let mut summary = acp_tool_summary(upd);
            if summary.is_empty() {
                summary = acp_title_summary(upd);
            }
            let name = acp_tool_name(upd);
            if name.is_some() || !summary.is_empty() {
                out.push(ParsedEvent::ToolUse {
                    id: id.clone(),
                    name: name.unwrap_or_default(),
                    summary,
                });
            }
            if let Some(status) = upd.get("status").and_then(Value::as_str)
                && matches!(status, "completed" | "failed")
            {
                out.push(ParsedEvent::ToolResult {
                    id,
                    ok: status == "completed",
                    summary: String::new(),
                });
            }
        }
        _ => {}
    }
    out
}

/// Redacts bearer tokens and common secret prefixes from stderr crash diagnostics.
pub fn redact_secrets(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let markers = ["bearer ", "basic ", "sk-", "ghp_", "xox", "token="];
    let mut out = String::with_capacity(text.len());
    let mut offset = 0;
    while let Some((start, marker)) = markers
        .iter()
        .filter_map(|m| lower[offset..].find(m).map(|at| (offset + at, *m)))
        .min_by_key(|(at, _)| *at)
    {
        let cred = if marker.ends_with(' ') || marker.ends_with('=') {
            start + marker.len()
        } else {
            start
        };
        let end = text[cred..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '&'))
            .map_or(text.len(), |at| cred + at);
        out.push_str(&text[offset..cred]);
        out.push_str("[REDACTED]");
        offset = end.max(start + marker.len());
    }
    out.push_str(&text[offset..]);
    out
}

/// Opens a visible interactive terminal window so the user can complete the agent's own login flow.
pub fn launch_sign_in_terminal(agent_id: &str) -> Result<(), String> {
    let cmd = match agent_id {
        "claude" => "claude",
        "codex" => "codex login",
        "opencode" => "opencode",
        "pi" => "pi",
        "grok" => "grok",
        "antigravity" => "agy acp --login",
        other => return Err(format!("unknown agent {other}")),
    };
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "Beryl Agent Sign-In", "cmd", "/K", cmd])
            .spawn()
            .map_err(|e| format!("open sign-in terminal: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
        Err("interactive sign-in launcher is implemented for Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_from_every_agent_shape() {
        let acp = parse_acp(
            &serde_json::json!({"method":"session/update","params":{"update":{"sessionUpdate":"plan","entries":[{"content":"Hero","status":"completed","priority":"high"},{"content":"Cards","status":"in_progress"}]}}}),
        );
        assert_eq!(
            acp,
            vec![ParsedEvent::Plan(vec![
                PlanEntry {
                    content: "Hero".into(),
                    status: "completed".into()
                },
                PlanEntry {
                    content: "Cards".into(),
                    status: "in_progress".into()
                },
            ])]
        );
        let claude = parse_claude(
            &serde_json::json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"t","name":"TodoWrite","input":{"todos":[{"content":"Nav","status":"pending","activeForm":"Building nav"}]}}]}}),
        );
        assert_eq!(
            claude,
            vec![ParsedEvent::Plan(vec![PlanEntry {
                content: "Nav".into(),
                status: "pending".into()
            }])]
        );
        let codex = parse_codex(
            &serde_json::json!({"type":"item.updated","item":{"id":"i","type":"todo_list","items":[{"text":"Footer","completed":true}]}}),
        );
        assert_eq!(
            codex,
            vec![ParsedEvent::Plan(vec![PlanEntry {
                content: "Footer".into(),
                status: "completed".into()
            }])]
        );
    }

    /// Direct mode follows the thread's access mode in each CLI's own terms.
    #[test]
    fn direct_access_modes() {
        let args = |agent: &str, access: &str| {
            build_launch(agent, "x", None, None, "hi", None, None, access).unwrap()
        };
        let claude = args("claude", "auto-edits").args.join(" ");
        assert!(claude.contains("--allowedTools mcp__beryl --disallowedTools Bash"));
        assert!(
            args("claude", "auto")
                .args
                .join(" ")
                .contains("mcp__beryl,Read,Grep")
        );
        assert!(
            args("claude", "full")
                .args
                .join(" ")
                .contains("--permission-mode bypassPermissions")
        );
        assert!(
            !args("claude", "full")
                .args
                .join(" ")
                .contains("--disallowedTools")
        );
        assert!(
            args("codex", "supervised")
                .args
                .join(" ")
                .contains("--sandbox read-only")
        );
        assert!(
            args("codex", "full")
                .args
                .join(" ")
                .contains("--sandbox danger-full-access")
        );
        let oc = |access: &str| args("opencode", access).env[0].1.clone();
        assert!(oc("supervised").contains(r#""bash":"deny""#));
        assert!(oc("auto").contains(r#""webfetch":"allow""#));
        assert!(oc("full").contains(r#""bash":"allow""#));
    }

    #[test]
    fn parses_claude_stream_events_and_tool_calls() {
        let delta = r#"{"type":"stream_event","session_id":"s1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hello"}}}"#;
        let evs = parse_line(StreamMode::ClaudeStreamJson, delta);
        assert!(evs.contains(&ParsedEvent::SessionId("s1".into())));
        assert!(evs.contains(&ParsedEvent::TextDelta("Hello".into())));

        let tool = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__beryl__create_frame","input":{"name":"Hero"}}]}}"#;
        let tevs = parse_line(StreamMode::ClaudeStreamJson, tool);
        assert_eq!(
            tevs,
            vec![ParsedEvent::ToolUse {
                id: "t1".into(),
                name: "mcp__beryl__create_frame".into(),
                summary: "name=Hero".into()
            }]
        );
    }

    #[test]
    fn parses_codex_opencode_and_acp_events() {
        let codex_msg =
            r#"{"type":"item.completed","item":{"id":"i1","type":"agent_message","text":"Done!"}}"#;
        assert_eq!(
            parse_line(StreamMode::CodexJsonl, codex_msg),
            vec![ParsedEvent::TextDelta("Done!".into())]
        );

        let oc_text = r#"{"type":"text","sessionID":"oc1","part":{"text":"Building"}}"#;
        assert!(
            parse_line(StreamMode::OpenCodeJsonl, oc_text)
                .contains(&ParsedEvent::TextDelta("Building".into()))
        );

        let acp_msg = r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi"}}}}"#;
        assert_eq!(
            parse_line(StreamMode::AcpRpc, acp_msg),
            vec![ParsedEvent::TextDelta("Hi".into())]
        );
    }

    #[test]
    fn resolves_npm_shims_instead_of_using_cmd() {
        // A folder of its own: another test used the same one and deleted it mid-run (D-238).
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let bin = dir.join("node_modules").join("pkg").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("tool.exe"), "").unwrap();
        std::fs::write(bin.join("cli.js"), "").unwrap();
        let exe_shim = dir.join("tool.cmd");
        std::fs::write(
            &exe_shim,
            "@ECHO off\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\pkg\\bin\\tool.exe\"   %*\r\n",
        )
        .unwrap();
        let (prog, lead) = super::resolve_shim(&exe_shim).unwrap();
        assert!(prog.ends_with("tool.exe") && lead.is_empty());
        let js_shim = dir.join("cli.cmd");
        std::fs::write(
            &js_shim,
            "endLocal & title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\pkg\\bin\\cli.js\" %*\r\n",
        )
        .unwrap();
        let (_, lead) = super::resolve_shim(&js_shim).unwrap();
        assert!(lead[0].ends_with("cli.js"));
        assert!(!super::cmd_safe("make it \"bold\" & fast"));
        assert!(super::cmd_safe("--model"));
    }

    #[test]
    fn redacts_tokens_from_stderr() {
        let clean = redact_secrets("Authorization: Bearer abc123secret failed");
        assert_eq!(clean, "Authorization: Bearer [REDACTED] failed");
    }

    #[test]
    fn acp_tool_rows_from_opencode_updates() {
        let line =
            |u: Value| json!({ "method": "session/update", "params": { "update": u } }).to_string();
        let first = parse_line(
            StreamMode::AcpRpc,
            &line(
                json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "name": "shell", "title": "shell", "kind": "execute", "rawInput": {} }),
            ),
        );
        assert!(matches!(&first[..], [ParsedEvent::ToolUse { name, .. }] if name == "shell"));
        let later = parse_line(
            StreamMode::AcpRpc,
            &line(
                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "in_progress", "kind": "execute", "title": "echo hi", "rawInput": { "command": "echo hi" } }),
            ),
        );
        assert!(
            matches!(&later[..], [ParsedEvent::ToolUse { summary, .. }] if summary == "echo hi")
        );
        let code = parse_line(
            StreamMode::AcpRpc,
            &line(
                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t2", "title": "execute", "kind": "other", "rawInput": { "code": "await search(\"todo\")" } }),
            ),
        );
        assert!(
            matches!(&code[..], [ParsedEvent::ToolUse { name, summary, .. }] if name.is_empty() && summary.contains("search"))
        );
    }
}
