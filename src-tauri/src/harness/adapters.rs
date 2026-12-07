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
    ToolUse { id: String, name: String, summary: String },
    ToolResult { id: String, ok: bool, summary: String },
    Error(String),
}

/// Resolves the command line, environment, and temp MCP config for running one turn.
pub fn build_launch(
    agent_id: &str,
    exe_path: &str,
    model_id: Option<&str>,
    prompt: &str,
    resume_id: Option<&str>,
    mcp: Option<&McpInjection>,
) -> Result<LaunchSpec, String> {
    let model = model_id.map(str::trim).filter(|m| !m.is_empty());
    let resume = resume_id.map(str::trim).filter(|r| !r.is_empty());

    match agent_id {
        "claude" => {
            let mut args = vec![
                "-p".into(),
                "--verbose".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--include-partial-messages".into(),
                "--permission-mode".into(),
                "acceptEdits".into(),
            ];
            let mut temp_files = Vec::new();
            if let Some(m) = mcp {
                let cfg_path = std::env::temp_dir().join(format!("beryl-mcp-{}.json", m.client_name));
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
                std::fs::write(&cfg_path, cfg.to_string()).map_err(|e| format!("write mcp config: {e}"))?;
                args.push("--mcp-config".into());
                args.push(cfg_path.display().to_string());
                temp_files.push(cfg_path);
            }
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.to_owned());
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
                mode: StreamMode::ClaudeStreamJson,
            })
        }

        "codex" => {
            let mut args = vec!["exec".into(), "--json".into(), "--skip-git-repo-check".into()];
            if let Some(m) = mcp {
                args.push("-c".into());
                args.push(format!("mcp_servers.beryl.url=\"{}\"", m.url));
                args.push("-c".into());
                args.push(format!("mcp_servers.beryl.http_headers.Authorization=\"Bearer {}\"", m.bearer_token));
            }
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.to_owned());
            }
            args.push("-".into());
            Ok(LaunchSpec {
                program: exe_path.to_owned(),
                args,
                env: vec![],
                stdin_prompt: Some(prompt.to_owned()),
                temp_files: vec![],
                mode: StreamMode::CodexJsonl,
            })
        }

        "opencode" => {
            let mut args = vec!["run".into(), "--format".into(), "json".into()];
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.to_owned());
            }
            args.push(prompt.to_owned());
            let mut env = Vec::new();
            if let Some(m) = mcp {
                let cfg = json!({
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
            }
            Ok(LaunchSpec {
                program: exe_path.to_owned(),
                args,
                env,
                stdin_prompt: None,
                temp_files: vec![],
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
                mode: StreamMode::ClaudeStreamJson,
            })
        }

        "antigravity" => Ok(LaunchSpec {
            program: exe_path.to_owned(),
            args: vec!["acp".into()],
            env: vec![],
            stdin_prompt: Some(prompt.to_owned()),
            temp_files: vec![],
            mode: StreamMode::AcpRpc,
        }),

        other => Err(format!("unsupported agent \"{other}\"")),
    }
}

/// Applies Windows cmd-wrapper handling so `.cmd`/`.bat` shims spawn reliably without flashing a console.
pub fn configure_command(spec: &LaunchSpec, cwd: &std::path::Path) -> Command {
    let mut cmd = if cfg!(windows)
        && (spec.program.to_ascii_lowercase().ends_with(".cmd") || spec.program.to_ascii_lowercase().ends_with(".bat"))
    {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(&spec.program).args(&spec.args);
        c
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
    cmd
}

/// Parses one NDJSON stdout line from a Direct-mode CLI into normalized events.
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
        for key in ["id", "frame", "parent", "name", "query", "selector", "topic"] {
            if let Some(val) = obj.get(key).and_then(Value::as_str) {
                parts.push(format!("{key}={}", val.chars().take(36).collect::<String>()));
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
                    let id = cb.get("id").and_then(Value::as_str).unwrap_or("tool").to_owned();
                    let name = cb.get("name").and_then(Value::as_str).unwrap_or("tool").to_owned();
                    out.push(ParsedEvent::ToolUse { id, name, summary: String::new() });
                }
            }
        }
        "assistant" => {
            if let Some(blocks) = v.pointer("/message/content").and_then(Value::as_array) {
                for b in blocks {
                    if b.get("type").and_then(Value::as_str) == Some("tool_use") {
                        let id = b.get("id").and_then(Value::as_str).unwrap_or("tool").to_owned();
                        let name = b.get("name").and_then(Value::as_str).unwrap_or("tool").to_owned();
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
                        let id = b.get("tool_use_id").and_then(Value::as_str).unwrap_or("tool").to_owned();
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
                let id = item.get("id").and_then(Value::as_str).unwrap_or("item").to_owned();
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
                    "mcp_tool_call" | "command_execution" => {
                        let name = item
                            .get("tool")
                            .or_else(|| item.get("name"))
                            .and_then(Value::as_str)
                            .unwrap_or(it)
                            .to_owned();
                        if kind == "item.started" {
                            let summary = summarize_input(item.get("arguments").unwrap_or(&Value::Null));
                            out.push(ParsedEvent::ToolUse { id, name, summary });
                        } else if kind == "item.completed" {
                            let ok = item.get("status").and_then(Value::as_str) != Some("failed");
                            out.push(ParsedEvent::ToolResult { id, ok, summary: name });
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
            if let Some(t) = v.pointer("/part/text").or_else(|| v.get("text")).and_then(Value::as_str) {
                out.push(ParsedEvent::TextDelta(t.to_owned()));
            }
        }
        "reasoning" => {
            if let Some(t) = v.pointer("/part/text").or_else(|| v.get("text")).and_then(Value::as_str) {
                out.push(ParsedEvent::ThoughtDelta(t.to_owned()));
            }
        }
        "tool_use" => {
            let id = v.pointer("/part/callID").and_then(Value::as_str).unwrap_or("tool").to_owned();
            let name = v.pointer("/part/tool").and_then(Value::as_str).unwrap_or("tool").to_owned();
            let summary = summarize_input(v.pointer("/part/state/input").unwrap_or(&Value::Null));
            out.push(ParsedEvent::ToolUse { id: id.clone(), name, summary });
            if let Some(status) = v.pointer("/part/state/status").and_then(Value::as_str)
                && matches!(status, "completed" | "error")
            {
                out.push(ParsedEvent::ToolResult { id, ok: status == "completed", summary: String::new() });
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
            let id = v.get("toolCallId").and_then(Value::as_str).unwrap_or("tool").to_owned();
            let name = v.get("toolName").and_then(Value::as_str).unwrap_or("tool").to_owned();
            let summary = summarize_input(v.get("args").unwrap_or(&Value::Null));
            out.push(ParsedEvent::ToolUse { id, name, summary });
        }
        "tool_execution_end" => {
            let id = v.get("toolCallId").and_then(Value::as_str).unwrap_or("tool").to_owned();
            let ok = !v.get("isError").and_then(Value::as_bool).unwrap_or(false);
            out.push(ParsedEvent::ToolResult { id, ok, summary: String::new() });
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
    let kind = upd.get("sessionUpdate").and_then(Value::as_str).unwrap_or("");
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
        "tool_call" => {
            let id = upd.get("toolCallId").and_then(Value::as_str).unwrap_or("tool").to_owned();
            let name = upd.get("title").and_then(Value::as_str).unwrap_or("tool").to_owned();
            out.push(ParsedEvent::ToolUse { id, name, summary: String::new() });
        }
        "tool_call_update" => {
            let id = upd.get("toolCallId").and_then(Value::as_str).unwrap_or("tool").to_owned();
            if let Some(status) = upd.get("status").and_then(Value::as_str)
                && matches!(status, "completed" | "failed")
            {
                out.push(ParsedEvent::ToolResult { id, ok: status == "completed", summary: String::new() });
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
        let cred = if marker.ends_with(' ') || marker.ends_with('=') { start + marker.len() } else { start };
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
        let codex_msg = r#"{"type":"item.completed","item":{"id":"i1","type":"agent_message","text":"Done!"}}"#;
        assert_eq!(parse_line(StreamMode::CodexJsonl, codex_msg), vec![ParsedEvent::TextDelta("Done!".into())]);

        let oc_text = r#"{"type":"text","sessionID":"oc1","part":{"text":"Building"}}"#;
        assert!(parse_line(StreamMode::OpenCodeJsonl, oc_text).contains(&ParsedEvent::TextDelta("Building".into())));

        let acp_msg = r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi"}}}}"#;
        assert_eq!(parse_line(StreamMode::AcpRpc, acp_msg), vec![ParsedEvent::TextDelta("Hi".into())]);
    }

    #[test]
    fn redacts_tokens_from_stderr() {
        let clean = redact_secrets("Authorization: Bearer abc123secret failed");
        assert_eq!(clean, "Authorization: Bearer [REDACTED] failed");
    }
}
