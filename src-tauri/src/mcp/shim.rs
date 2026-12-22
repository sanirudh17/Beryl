// SPDX-License-Identifier: AGPL-3.0-only
//! `beryl mcp --client <name>`: a stdio ↔ HTTP bridge for MCP clients that only speak stdio.
//!
//! It reads newline-delimited JSON-RPC from stdin, posts each message to the running app's server
//! with the client's token, and writes every reply as one line to stdout. The app is found through
//! `<config>/mcp.json`, written at start. When Beryl is not open the bridge opens it (detached, so
//! the agent's terminal closing does not close it) and waits for its server; when Beryl restarts
//! (a new port, sessions gone) the bridge reconnects and replays the client's handshake, so the
//! agent never sees the gap. A request it cannot deliver gets a JSON-RPC error, never a dead pipe.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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

/// Holds the token of a turn Beryl's dock started.
pub const TOKEN_ENV: &str = "BERYL_MCP_TOKEN";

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

/// How long the bridge waits for a Beryl it opened to start its server.
const START_WAIT: Duration = Duration::from_secs(30);

/// The server's address from the discovery file, when the file is there and names this computer.
/// The bridge token Beryl wrote beside its URL at start (D-212): any agent can connect with it.
fn read_bridge_token(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(discovery_file(dir)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v["bridge"].as_str().filter(|t| !t.is_empty()).map(str::to_owned)
}

fn read_url(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(discovery_file(dir)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let url = v["url"].as_str()?.to_owned();
    (url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")).then_some(url)
}

/// Whether something answers on the URL's port.
fn listening(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let host = rest.split('/').next().unwrap_or_default().replace("localhost", "127.0.0.1");
    host.parse::<std::net::SocketAddr>()
        .is_ok_and(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_millis(400)).is_ok())
}

/// Opens Beryl as its own process, outside the agent's console and job, so it stays open when
/// the agent's command or terminal ends, and with no window: the Start menu shows it.
fn open_beryl(dir: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(&exe);
    // Hidden: an agent working never puts Beryl in front of the user (D-216).
    cmd.arg("--background");
    // The copy this bridge reads, not the one that happens to have started the agent: a Beryl with
    // its own data folder passes that folder on, and copies with one do not notice each other.
    if config_dir().as_deref() == Some(dir) {
        for k in ["BERYL_DATA_DIR", "WEBVIEW2_USER_DATA_FOLDER", "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] {
            cmd.env_remove(k);
        }
    } else {
        cmd.env("BERYL_DATA_DIR", dir).env("WEBVIEW2_USER_DATA_FOLDER", dir.join("webview"));
    }
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED: u32 = 0x0000_0008 | 0x0000_0200; // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        const BREAKAWAY: u32 = 0x0100_0000; // CREATE_BREAKAWAY_FROM_JOB
        cmd.creation_flags(DETACHED | BREAKAWAY);
        if cmd.spawn().is_ok() {
            return Ok(());
        }
        // A job that forbids breaking away: start it inside the job rather than not at all.
        cmd.creation_flags(DETACHED);
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("could not open Beryl ({e})"))
}

/// The live server's URL: the discovery file's when it answers, else Beryl opened and waited for.
fn server(dir: &Path, fixed: Option<&str>) -> Result<String, String> {
    if let Some(u) = fixed {
        return Ok(u.to_owned());
    }
    if let Some(u) = read_url(dir).filter(|u| listening(u)) {
        return Ok(u);
    }
    open_beryl(dir)?;
    let t0 = Instant::now();
    while t0.elapsed() < START_WAIT {
        std::thread::sleep(Duration::from_millis(250));
        if let Some(u) = read_url(dir).filter(|u| listening(u)) {
            return Ok(u);
        }
    }
    Err("Beryl did not start within 30 seconds. Open Beryl from the Start menu, then try again".into())
}

struct Reply {
    status: u16,
    session: Option<String>,
    sse: bool,
    body: String,
}

/// One id for this bridge's whole conversation (D-233): Beryl keeps what the conversation did
/// under it when its MCP session changes or Beryl restarts.
fn conversation() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| format!("conv-{:016x}{:016x}", rand::random::<u64>(), rand::random::<u64>()))
}

fn post(agent: &ureq::Agent, url: &str, token: &str, name: &str, session: Option<&str>, line: &str) -> Result<Reply, String> {
    let mut req = agent
        .post(url)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("authorization", &format!("Bearer {token}"))
        .header(crate::mcp::CLIENT_HEADER, name)
        .header(crate::mcp::CONVERSATION_HEADER, conversation());
    if let Some(s) = session {
        req = req.header("mcp-session-id", s);
    }
    let mut res = req.send(line).map_err(|e| e.to_string())?;
    let session = res.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let status = res.status().as_u16();
    let sse = res.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.contains("event-stream"));
    let body = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
    Ok(Reply { status, session, sse, body })
}

/// A JSON-RPC error for a request the bridge could not deliver (notifications get none).
fn rpc_error(line: &str, message: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let id = v.get("id")?.clone();
    Some(serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": message}}).to_string())
}

fn is_initialize(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line).is_ok_and(|v| v["method"] == "initialize")
}

/// The name an agent gives in its handshake (`clientInfo.name`), e.g. "claude-code".
fn handshake_name(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    v["params"]["clientInfo"]["name"].as_str().filter(|n| !n.trim().is_empty()).map(str::to_owned)
}

/// The answer to `server/discover`, which newer clients (Codex 0.179) send before anything else.
/// Beryl speaks the `initialize` handshake, and "method not found" is what sends a client there;
/// any other error makes it give the server up.
fn no_discovery(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v["method"] != "server/discover" {
        return None;
    }
    let id = v.get("id")?;
    Some(serde_json::json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "Method not found" } }).to_string())
}

fn bridge(args: &[String]) -> Result<(), String> {
    // `--config-dir` names the folder of a Beryl started with its own data folder (BERYL_DATA_DIR).
    let dir = match arg(args, "--config-dir") {
        Some(d) => PathBuf::from(d),
        None => config_dir().ok_or("cannot find the config folder")?,
    };
    let fixed = arg(args, "--url");
    if let Some(u) = &fixed
        && !u.starts_with("http://127.0.0.1:")
        && !u.starts_with("http://localhost:")
    {
        return Err("the server must be on this computer".into());
    }
    // No setup needed (D-212): a client set up in Connect AI uses its own token; any other agent
    // uses the bridge token Beryl publishes at start, named by --client or by its handshake.
    let client = arg(args, "--client");
    let mut name = client.clone().unwrap_or_default();
    let token_for = |dir: &Path| -> Result<String, String> {
        // The environment for a turn Beryl started itself: a command line is readable by others.
        if let Some(t) = arg(args, "--token").or_else(|| std::env::var(TOKEN_ENV).ok().filter(|t| !t.is_empty())) {
            return Ok(t);
        }
        if let Some(c) = &client {
            let text = std::fs::read_to_string(dir.join("mcp-clients.json")).unwrap_or_default();
            let saved: HashMap<String, String> = serde_json::from_str(&text).unwrap_or_default();
            if let Some(t) = saved.get(c) {
                return Ok(t.clone());
            }
        }
        read_bridge_token(dir).ok_or_else(|| "Beryl is running but did not publish a connection key: update Beryl".to_owned())
    };

    let agent = ureq::Agent::config_builder().http_status_as_error(false).build().new_agent();
    let mut url: Option<String> = None;
    let mut session: Option<String> = None;
    // The client's handshake, replayed when Beryl restarts and its sessions are gone.
    let mut handshake: Vec<String> = Vec::new();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = no_discovery(&line) {
            writeln!(out, "{answer}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
            continue;
        }
        if is_initialize(&line) {
            handshake.clear();
            session = None;
            if client.is_none()
                && let Some(n) = handshake_name(&line)
            {
                name = n;
            }
        }
        let mut reply = None;
        let mut problem = String::new();
        // One retry: the first failure may be a Beryl that closed or restarted since the last call.
        for attempt in 0..2 {
            let u = match url.clone().map_or_else(|| server(&dir, fixed.as_deref()), Ok) {
                Ok(u) => u,
                Err(e) => {
                    problem = e;
                    break;
                }
            };
            let token = match token_for(&dir) {
                Ok(t) => t,
                Err(e) => {
                    problem = e;
                    break;
                }
            };
            // A fresh connection: replay the handshake first, so the server knows this client.
            if attempt > 0 || (url.is_none() && !handshake.is_empty()) {
                session = None;
                for h in &handshake {
                    if let Ok(r) = post(&agent, &u, &token, &name, session.as_deref(), h) {
                        session = r.session.or(session);
                    }
                }
            }
            url = Some(u.clone());
            match post(&agent, &u, &token, &name, session.as_deref(), &line) {
                Ok(r) if r.status == 401 => {
                    problem = "Beryl refused the connection key; restart Beryl, or reconnect this client in Settings › Connect AI".into();
                    break;
                }
                // 404/400: a session from before Beryl restarted. Reconnect and replay once.
                Ok(r) if (r.status == 404 || r.status == 400) && attempt == 0 && !is_initialize(&line) => {
                    url = None;
                    problem = format!("Beryl answered {}", r.status);
                }
                Ok(r) => {
                    reply = Some(r);
                    break;
                }
                Err(e) => {
                    url = None;
                    problem = format!("Beryl did not answer ({e})");
                }
            }
        }
        let Some(r) = reply else {
            if let Some(err) = rpc_error(&line, &problem) {
                writeln!(out, "{err}").map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
            }
            continue;
        };
        if let Some(s) = r.session {
            session = Some(s);
        }
        let v: Option<serde_json::Value> = serde_json::from_str(&line).ok();
        let method = v.as_ref().and_then(|v| v["method"].as_str()).unwrap_or_default();
        if method == "initialize" || method == "notifications/initialized" {
            handshake.push(line.clone());
        }
        if r.status == 202 || r.body.trim().is_empty() {
            continue;
        }
        for msg in messages(&r.body, r.sse) {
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
    fn undeliverable_requests_get_an_error_and_notifications_none() {
        let e = super::rpc_error(r#"{"jsonrpc":"2.0","id":7,"method":"tools/call"}"#, "gone").unwrap();
        assert!(e.contains(r#""id":7"#) && e.contains("gone"), "{e}");
        assert!(super::rpc_error(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, "gone").is_none());
    }

    #[test]
    fn a_client_that_asks_for_discovery_is_sent_to_initialize() {
        let e = super::no_discovery(r#"{"jsonrpc":"2.0","id":0,"method":"server/discover","params":{}}"#).unwrap();
        assert!(e.contains("-32601") && e.contains(r#""id":0"#), "{e}");
        assert!(super::no_discovery(r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#).is_none());
    }

    #[test]
    fn reads_the_discovery_file_only_for_this_computer() {
        // A folder of its own: tests run in parallel in one process (D-238).
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().to_path_buf();
        std::fs::write(super::discovery_file(&d), r#"{"url":"http://127.0.0.1:4000/mcp"}"#).unwrap();
        assert_eq!(super::read_url(&d).as_deref(), Some("http://127.0.0.1:4000/mcp"));
        std::fs::write(super::discovery_file(&d), r#"{"url":"http://example.com/mcp"}"#).unwrap();
        assert_eq!(super::read_url(&d), None);
    }

    #[test]
    fn reads_sse_and_json() {
        let sse = "id: 1\nevent: message\ndata: {\"a\":1}\n\ndata:\ndata: {\"b\":2}\n";
        assert_eq!(super::messages(sse, true), vec!["{\"a\":1}", "{\"b\":2}"]);
        assert_eq!(super::messages("{\n\"c\":3}\n", false), vec!["{ \"c\":3}"]);
    }
}
