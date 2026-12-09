// SPDX-License-Identifier: AGPL-3.0-only
//! `beryl mcp --client <name>`: a stdio ↔ HTTP bridge for MCP clients that only speak stdio.
//!
//! It reads newline-delimited JSON-RPC from stdin, posts each message to the running app's server
//! with the client's token, and writes every reply as one line to stdout. The app must be running;
//! the shim finds it through `<config>/mcp.json`, written at start.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// Where the app writes its server URL, so the shim can find it.
pub fn discovery_file(config_dir: &Path) -> PathBuf {
    config_dir.join("mcp.json")
}

fn config_dir() -> Option<PathBuf> {
    // Same folder Tauri uses for app_config_dir: %APPDATA%\<identifier> on Windows.
    let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    })?;
    Some(base.join("app.beryl.desktop"))
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// Runs the shim; returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    match bridge(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("beryl mcp: {e}");
            1
        }
    }
}

fn bridge(args: &[String]) -> Result<(), String> {
    // `--config-dir` names the folder of a Beryl started with its own data folder (BERYL_DATA_DIR).
    let dir = match arg(args, "--config-dir") {
        Some(d) => PathBuf::from(d),
        None => config_dir().ok_or("cannot find the config folder")?,
    };
    let url = match arg(args, "--url") {
        Some(u) => u,
        None => {
            let text = std::fs::read_to_string(discovery_file(&dir)).map_err(|_| "Beryl is not running: open it first")?;
            let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            v["url"].as_str().ok_or("Beryl's server address is missing: restart Beryl")?.to_owned()
        }
    };
    if !url.starts_with("http://127.0.0.1:") && !url.starts_with("http://localhost:") {
        return Err("the server must be on this computer".into());
    }
    let token = match arg(args, "--token") {
        Some(t) => t,
        None => {
            let client = arg(args, "--client").ok_or("pass --client <name> (as set up in Connect AI) or --token")?;
            let text = std::fs::read_to_string(dir.join("mcp-clients.json")).unwrap_or_default();
            let saved: HashMap<String, String> = serde_json::from_str(&text).unwrap_or_default();
            saved.get(&client).cloned().ok_or_else(|| format!("no token for {client}: connect it in Beryl first"))?
        }
    };

    let agent = ureq::Agent::config_builder().http_status_as_error(false).build().new_agent();
    let mut session: Option<String> = None;
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let mut req = agent
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("authorization", &format!("Bearer {token}"));
        if let Some(s) = &session {
            req = req.header("mcp-session-id", s);
        }
        let mut res = req.send(line.as_str()).map_err(|e| format!("Beryl did not answer ({e}); is it still open?"))?;
        if let Some(s) = res.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            session = Some(s.to_owned());
        }
        let status = res.status().as_u16();
        let sse = res.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.contains("event-stream"));
        let body = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
        if status == 401 {
            return Err("Beryl refused the token: reconnect this client in Connect AI".into());
        }
        if status == 202 || body.trim().is_empty() {
            continue;
        }
        for msg in messages(&body, sse) {
            writeln!(out, "{msg}").map_err(|e| e.to_string())?;
        }
        out.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The JSON-RPC messages in a reply: the body itself, or each `data:` line of an SSE stream.
fn messages(body: &str, sse: bool) -> Vec<String> {
    if !sse {
        return vec![body.trim().replace('\n', " ")];
    }
    body.lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .map(str::trim)
        .filter(|d| d.starts_with('{'))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_sse_and_json() {
        let sse = "id: 1\nevent: message\ndata: {\"a\":1}\n\ndata:\ndata: {\"b\":2}\n";
        assert_eq!(super::messages(sse, true), vec!["{\"a\":1}", "{\"b\":2}"]);
        assert_eq!(super::messages("{\n\"c\":3}\n", false), vec!["{ \"c\":3}"]);
    }
}
