// SPDX-License-Identifier: AGPL-3.0-only
//! Connect AI (BUILD §6, External MCP clients): set up Claude Code, Codex, OpenCode, Pi, Grok
//! Build, Antigravity and Cursor, running on their own, to use Beryl's canvas. An app that is not
//! on this computer cannot be connected; its row offers its install page instead.
//!
//! Every client reaches Beryl through the stdio bridge (`beryl mcp --client <id>`), which reads
//! the client's own token from Beryl's config folder. So a client's settings never hold a token,
//! and disconnecting (forgetting the token) cuts it off even if its settings stay.
//!
//! Clients with a command for it (Claude Code) are set up with that command; the rest by
//! writing their settings file. A file is changed only when it is plain JSON (or TOML, for
//! Codex): a file with comments is left alone and the entry is shown to paste in. The previous
//! file is kept beside it as `<name>.beryl-bak`.

use crate::mcp::Mcp;
use serde::Serialize;
use serde_json::{Value, json};
use specta::Type;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// How a client is set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    /// Its own command adds Beryl (`claude mcp add`).
    Command,
    /// Beryl writes an entry into its settings file.
    Config,
    /// It has no MCP settings Beryl can write: the user pastes the command into it.
    Manual,
}

/// Where a client stands, for its row and status dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Made a request in the last two minutes.
    Live,
    /// Set up and allowed, waiting for the client to start.
    Ready,
    /// Allowed, but its settings do not name Beryl (or cannot be read).
    Allowed,
    /// Not set up.
    Off,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ClientStatus {
    pub id: String,
    pub name: String,
    pub method: Method,
    pub state: State,
    /// The client is on this computer (its command on PATH or its settings folder exists).
    pub installed: bool,
    /// Its settings name Beryl.
    pub configured: bool,
    /// Seconds since its last request, if it made one since Beryl started.
    pub seen_secs_ago: Option<u32>,
    /// The command that adds Beryl, ready to paste in a terminal (Command clients), or the
    /// bridge command to paste into the client's MCP settings.
    pub command: String,
    /// Exact executable path for clients with separate Command and Args fields (e.g. GOAT, stdio).
    pub command_bin: String,
    /// Exact argument list for clients with separate Command and Args fields.
    pub command_args: Vec<String>,
    /// The settings file Beryl writes, for Config clients.
    pub config_path: Option<String>,
    /// The entry to paste, as it would be written.
    pub snippet: String,
    /// One line on anything particular to this client.
    pub note: Option<String>,
    /// Its official install page.
    pub install_url: String,
}

struct Def {
    id: &'static str,
    name: &'static str,
    method: Method,
    /// Commands that show it is installed.
    bins: &'static [&'static str],
    /// Its official install page, opened by Install.
    install: &'static str,
}

const CLIENTS: &[Def] = &[
    Def { id: "claude-code", name: "Claude Code", method: Method::Command, bins: &["claude"], install: "https://docs.anthropic.com/en/docs/claude-code/setup" },
    Def { id: "codex", name: "Codex", method: Method::Config, bins: &["codex"], install: "https://developers.openai.com/codex/cli" },
    Def { id: "opencode", name: "OpenCode", method: Method::Config, bins: &["opencode"], install: "https://opencode.ai/docs" },
    Def { id: "goat", name: "GOAT", method: Method::Manual, bins: &["goat"], install: "https://goat.dev" },
    Def { id: "pi", name: "Pi", method: Method::Manual, bins: &["pi"], install: "https://www.npmjs.com/package/@mariozechner/pi-coding-agent" },
    Def { id: "grok", name: "Grok Build", method: Method::Manual, bins: &["grok"], install: "https://x.ai/cli" },
    Def { id: "antigravity", name: "Antigravity", method: Method::Config, bins: &["antigravity", "agy"], install: "https://antigravity.google/docs/cli/install" },
    Def { id: "cursor", name: "Cursor", method: Method::Config, bins: &["cursor"], install: "https://cursor.com/download" },
    Def { id: "stdio", name: "Any MCP client (stdio)", method: Method::Manual, bins: &[], install: "https://modelcontextprotocol.io" },
];

const LIVE_FOR: Duration = Duration::from_secs(120);

/// The home folder clients keep their settings in. `BERYL_CLIENT_HOME` stands in for it in tests
/// and in a Beryl started with its own data folder, so trying Connect AI never touches the
/// user's real settings.
fn home() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("BERYL_CLIENT_HOME") {
        return Some(PathBuf::from(h));
    }
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

fn config_path(id: &str, home: &Path) -> Option<PathBuf> {
    Some(match id {
        "claude-code" => home.join(".claude.json"),
        "codex" => match std::env::var_os("CODEX_HOME").filter(|_| std::env::var_os("BERYL_CLIENT_HOME").is_none()) {
            Some(c) => PathBuf::from(c).join("config.toml"),
            None => home.join(".codex").join("config.toml"),
        },
        "opencode" => home.join(".config").join("opencode").join("opencode.json"),
        "antigravity" => home.join(".gemini").join("antigravity").join("mcp_config.json"),
        "cursor" => home.join(".cursor").join("mcp.json"),
        _ => return None,
    })
}

/// The bridge command for a client: this Beryl, `mcp --client <id>`, and its config folder when
/// it runs with a data folder of its own.
fn bridge(mcp: &Mcp, id: &str) -> (String, Vec<String>) {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "beryl".into());
    let mut args = if id == "stdio" {
        vec!["mcp".to_owned()]
    } else {
        vec!["mcp".to_owned(), "--client".to_owned(), id.to_owned()]
    };
    if std::env::var_os("BERYL_DATA_DIR").is_some()
        && let Some(d) = mcp.config_dir()
    {
        args.push("--config-dir".into());
        args.push(d.display().to_string());
    }
    (exe, args)
}

fn quote(s: &str) -> String {
    if s.contains([' ', '"', '\'']) { format!("\"{}\"", s.replace('"', "\\\"")) } else { s.to_owned() }
}

fn command_line(exe: &str, args: &[String]) -> String {
    std::iter::once(exe).chain(args.iter().map(String::as_str)).map(quote).collect::<Vec<_>>().join(" ")
}

/// The entry for Beryl in a client's settings.
fn entry(id: &str, exe: &str, args: &[String]) -> Value {
    match id {
        "opencode" => {
            let mut cmd = vec![exe.to_owned()];
            cmd.extend(args.iter().cloned());
            json!({ "type": "local", "command": cmd, "enabled": true })
        }
        "claude-code" => json!({ "type": "stdio", "command": exe, "args": args, "env": {} }),
        _ => json!({ "command": exe, "args": args }),
    }
}

/// The JSON path to the servers table in a client's settings.
fn table(id: &str) -> &'static str {
    match id {
        "opencode" => "mcp",
        _ => "mcpServers",
    }
}

fn toml_entry(exe: &str, args: &[String]) -> String {
    let s = |v: &str| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""));
    format!(
        "[mcp_servers.beryl]\ncommand = {}\nargs = [{}]\n",
        s(exe),
        args.iter().map(|a| s(a)).collect::<Vec<_>>().join(", ")
    )
}

fn on_path(bin: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ".ps1", ""] } else { &[""] };
    std::env::split_paths(&path).any(|dir| exts.iter().any(|e| dir.join(format!("{bin}{e}")).is_file()))
}

/// Removes `//` and `/* */` comments outside strings, to tell a JSON-with-comments file apart.
fn strip_comments(s: &str) -> String {
    let (mut out, mut it) = (String::with_capacity(s.len()), s.chars().peekable());
    let mut in_str = false;
    while let Some(c) = it.next() {
        if in_str {
            out.push(c);
            if c == '\\' {
                if let Some(n) = it.next() {
                    out.push(n);
                }
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
            out.push(c);
        } else if c == '/' && it.peek() == Some(&'/') {
            for n in it.by_ref() {
                if n == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if c == '/' && it.peek() == Some(&'*') {
            it.next();
            let mut last = ' ';
            for n in it.by_ref() {
                if last == '*' && n == '/' {
                    break;
                }
                last = n;
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A client's settings, read for a change. `Ok(None)` when the file does not exist yet.
fn read_json(path: &Path) -> Result<Option<Value>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    if text.trim().is_empty() {
        return Ok(None);
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if v.is_object() => Ok(Some(v)),
        Ok(_) => Err(format!("{} is not a JSON object; add the entry by hand", path.display())),
        Err(_) if serde_json::from_str::<Value>(&strip_comments(&text)).is_ok() => Err(format!(
            "{} has comments, which Beryl will not rewrite; paste the entry into it instead",
            path.display()
        )),
        Err(e) => Err(format!("{} is not valid JSON ({e}); fix it or add the entry by hand", path.display())),
    }
}

/// Whether a client's settings name Beryl.
fn configured(id: &str, path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    if id == "codex" {
        return text.lines().any(|l| l.trim() == "[mcp_servers.beryl]");
    }
    let v = serde_json::from_str::<Value>(&text).or_else(|_| serde_json::from_str(&strip_comments(&text)));
    v.ok().is_some_and(|v| v.get(table(id)).and_then(|t| t.get("beryl")).is_some())
}

fn backup(path: &Path) -> Result<(), String> {
    if path.exists() {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".beryl-bak");
        std::fs::copy(path, path.with_file_name(name)).map_err(|e| format!("cannot back up {}: {e}", path.display()))?;
    }
    Ok(())
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    backup(path)?;
    // Write beside it, then move over it, so a client reading it never sees half a file.
    let tmp = path.with_extension("beryl-tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Sets (`Some`) or removes (`None`) Beryl's entry in a JSON settings file.
fn set_json(id: &str, path: &Path, value: Option<Value>) -> Result<(), String> {
    let mut doc = read_json(path)?.unwrap_or_else(|| json!({}));
    let root = doc.as_object_mut().ok_or("not a JSON object")?;
    let key = table(id);
    match value {
        Some(v) => {
            let t = root.entry(key).or_insert_with(|| json!({}));
            let t = t.as_object_mut().ok_or_else(|| format!("{key} in {} is not an object", path.display()))?;
            t.insert("beryl".into(), v);
        }
        None => {
            let Some(t) = root.get_mut(key).and_then(Value::as_object_mut) else { return Ok(()) };
            if t.remove("beryl").is_none() {
                return Ok(());
            }
        }
    }
    write_file(path, &(serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n"))
}

/// Sets or removes the `[mcp_servers.beryl]` table in Codex's TOML, keeping every other line.
fn set_toml(path: &Path, section: Option<&str>) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let mut out = String::new();
    let mut skipping = false;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with('[') {
            skipping = t == "[mcp_servers.beryl]" || t.starts_with("[mcp_servers.beryl.");
        }
        if !skipping {
            out.push_str(line);
        }
    }
    if section.is_none() && out == text {
        return Ok(());
    }
    if let Some(s) = section {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        if !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(s);
    }
    write_file(path, &out)
}

fn status(mcp: &Mcp, def: &Def, home: Option<&Path>) -> ClientStatus {
    let (exe, args) = bridge(mcp, def.id);
    let path = home.and_then(|h| config_path(def.id, h));
    let configured = def.method != Method::Manual && path.as_deref().is_some_and(|p| configured(def.id, p));
    let installed = def.id == "stdio"
        || def.bins.iter().any(|b| on_path(b))
        || (def.id == "goat" && home.is_some_and(|h| h.join(".goat").is_dir()))
        || path.as_deref().and_then(Path::parent).is_some_and(|d| d.is_dir() && def.method == Method::Config);
    let seen = mcp.last_seen(def.id).and_then(|t| SystemTime::now().duration_since(t).ok());
    // Settings that name Beryl are enough (D-216): the bridge connects with Beryl's own key, so
    // nothing needs connecting again after an update, a reinstall or a setup made by hand.
    let allowed = def.id == "stdio" || mcp.has_token(def.id) || configured;
    let state = match () {
        _ if allowed && seen.is_some_and(|d| d < LIVE_FOR) => State::Live,
        _ if allowed && (configured || def.method == Method::Manual) => State::Ready,
        _ if allowed => State::Allowed,
        _ => State::Off,
    };
    let bridge_cmd = command_line(&exe, &args);
    let (command, snippet) = match def.id {
        "claude-code" => (
            format!("claude mcp add --scope user beryl -- {bridge_cmd}"),
            serde_json::to_string_pretty(&json!({ "mcpServers": { "beryl": entry(def.id, &exe, &args) } })).unwrap_or_default(),
        ),
        "codex" => (bridge_cmd, toml_entry(&exe, &args)),
        "goat" | "stdio" => (
            bridge_cmd,
            serde_json::to_string_pretty(&json!({ "mcpServers": { "beryl": { "command": exe, "args": args } } })).unwrap_or_default(),
        ),
        _ if def.method == Method::Manual => (bridge_cmd.clone(), bridge_cmd),
        id => (
            bridge_cmd,
            serde_json::to_string_pretty(&json!({ table(id): { "beryl": entry(id, &exe, &args) } })).unwrap_or_default(),
        ),
    };
    let note = match def.id {
        "goat" => Some("Add in GOAT under Settings → Integrations → MCP servers using the Command and Args above. Applies to new threads started after saving.".to_owned()),
        "stdio" => Some("Works with any stdio MCP client via Beryl's zero-setup bridge token. Applies to new threads started after saving.".to_owned()),
        "pi" => Some("Pi has no MCP settings of its own: add the command to an MCP extension, or use Pi from Beryl's agent dock.".to_owned()),
        "grok" => Some("Add the command as a stdio MCP server in Grok Build, or use Grok Build from Beryl's agent dock.".to_owned()),
        "antigravity" => Some("Writes ~/.gemini/antigravity/mcp_config.json for standalone Antigravity. If you run Antigravity inside GOAT, configure GOAT above instead.".to_owned()),
        "cursor" => Some("Restart Cursor after connecting so it picks up the new server.".to_owned()),
        _ => None,
    };
    ClientStatus {
        id: def.id.to_owned(),
        name: def.name.to_owned(),
        method: def.method,
        state,
        installed,
        configured,
        seen_secs_ago: seen.map(|d| d.as_secs().min(u32::MAX as u64) as u32),
        command,
        command_bin: exe,
        command_args: args,
        config_path: path.filter(|_| def.method == Method::Config).map(|p| p.display().to_string()),
        snippet,
        note,
        install_url: def.install.to_owned(),
    }
}

/// Brings every client's Beryl entry up to date (D-216): after an update or a move, an entry that
/// names an old path or old arguments is rewritten, so no one has to disconnect and connect again.
/// Only the installed Beryl does this: a dev build or a test copy (its own data folder) would point
/// the user's apps at itself.
pub fn refresh(mcp: &Mcp) {
    let Ok(exe) = std::env::current_exe() else { return };
    let under_target = exe.components().any(|c| c.as_os_str().eq_ignore_ascii_case("target"));
    if cfg!(debug_assertions) || under_target || std::env::var_os("BERYL_DATA_DIR").is_some() {
        return;
    }
    let Some(home) = home() else { return };
    for d in CLIENTS.iter().filter(|d| d.method != Method::Manual) {
        let path = match d.method {
            Method::Command => home.join(".claude.json"),
            _ => match config_path(d.id, &home) {
                Some(p) => p,
                None => continue,
            },
        };
        if !configured(d.id, &path) {
            continue;
        }
        let (exe, args) = bridge(mcp, d.id);
        let result = if d.id == "codex" {
            let want = toml_entry(&exe, &args);
            if std::fs::read_to_string(&path).is_ok_and(|t| t.contains(&want)) { Ok(()) } else { set_toml(&path, Some(&want)) }
        } else {
            let want = entry(d.id, &exe, &args);
            let have = read_json(&path).ok().flatten().and_then(|v| v.get(table(d.id)).and_then(|t| t.get("beryl")).cloned());
            if have.as_ref() == Some(&want) { Ok(()) } else { set_json(d.id, &path, Some(want)) }
        };
        match result {
            Ok(()) => {}
            Err(e) => tracing::warn!(client = d.id, %e, "could not bring Beryl's entry up to date"),
        }
    }
}

fn def(id: &str) -> Result<&'static Def, String> {
    CLIENTS.iter().find(|d| d.id == id).ok_or_else(|| {
        format!("{id} is not a client Beryl sets up ({})", CLIENTS.iter().map(|d| d.id).collect::<Vec<_>>().join(", "))
    })
}

pub fn clients(mcp: &Mcp) -> Vec<ClientStatus> {
    let home = home();
    CLIENTS.iter().map(|d| status(mcp, d, home.as_deref())).collect()
}

/// Allows a client (makes its token) and, when `write` is set, adds Beryl to its settings.
pub fn connect(mcp: &Mcp, id: &str, write: bool) -> Result<ClientStatus, String> {
    let d = def(id)?;
    let home_dir = home();
    if !status(mcp, d, home_dir.as_deref()).installed {
        return Err(format!("{} is not on this computer. Install it first, then connect it.", d.name));
    }
    mcp.token_for(d.id)?;
    let home = home().ok_or("cannot find your home folder")?;
    if write {
        let (exe, args) = bridge(mcp, d.id);
        match d.method {
            Method::Manual => {}
            Method::Command if std::env::var_os("BERYL_CLIENT_HOME").is_none() => {
                if !on_path("claude") {
                    return Err("Claude Code is not on PATH: install it, or copy the command and run it where it is".into());
                }
                // Replace an older entry, then add this one.
                let _ = run("claude", &["mcp", "remove", "--scope", "user", "beryl"]);
                let mut a: Vec<&str> = vec!["mcp", "add", "--scope", "user", "beryl", "--", &exe];
                a.extend(args.iter().map(String::as_str));
                run("claude", &a)?;
            }
            Method::Command => set_json(d.id, &home.join(".claude.json"), Some(entry(d.id, &exe, &args)))?,
            Method::Config if d.id == "codex" => {
                set_toml(&config_path(d.id, &home).ok_or("no settings file")?, Some(&toml_entry(&exe, &args)))?
            }
            Method::Config => set_json(d.id, &config_path(d.id, &home).ok_or("no settings file")?, Some(entry(d.id, &exe, &args)))?,
        }
    }
    Ok(status(mcp, d, Some(&home)))
}

/// Forgets a client's token and takes Beryl out of its settings.
pub fn disconnect(mcp: &Mcp, id: &str) -> Result<ClientStatus, String> {
    let d = def(id)?;
    let home = home().ok_or("cannot find your home folder")?;
    match d.method {
        Method::Manual => {}
        Method::Command if std::env::var_os("BERYL_CLIENT_HOME").is_none() => {
            if on_path("claude") && configured(d.id, &home.join(".claude.json")) {
                run("claude", &["mcp", "remove", "--scope", "user", "beryl"])?;
            }
        }
        Method::Command => set_json(d.id, &home.join(".claude.json"), None)?,
        Method::Config if d.id == "codex" => set_toml(&config_path(d.id, &home).ok_or("no settings file")?, None)?,
        Method::Config => {
            let path = config_path(d.id, &home).ok_or("no settings file")?;
            if configured(d.id, &path) {
                set_json(d.id, &path, None)?;
            }
        }
    }
    mcp.revoke_client(d.id)?;
    Ok(status(mcp, d, Some(&home)))
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let mut cmd = std::process::Command::new(if cfg!(windows) { "cmd" } else { program });
    if cfg!(windows) {
        cmd.arg("/C").arg(program);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.args(args).output().map_err(|e| format!("cannot run {program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("it failed");
        Err(format!("{program} {}: {msg}", args.join(" ")))
    }
}

type McpState<'a> = tauri::State<'a, Arc<Mcp>>;

/// Every client Connect AI sets up, with its status.
#[tauri::command]
#[specta::specta]
pub fn connect_clients(mcp: McpState<'_>) -> Vec<ClientStatus> {
    clients(&mcp)
}

/// Allows a client and, with `write`, adds Beryl to its settings (the user clicked Connect).
#[tauri::command]
#[specta::specta]
pub fn connect_client(mcp: McpState<'_>, id: String, write: bool) -> Result<ClientStatus, String> {
    connect(&mcp, &id, write)
}

/// Disconnects a client: its token is forgotten and Beryl leaves its settings.
#[tauri::command]
#[specta::specta]
pub fn disconnect_client(mcp: McpState<'_>, id: String) -> Result<ClientStatus, String> {
    disconnect(&mcp, &id)
}

/// Opens a client's official install page in the browser. Only the pages in Beryl's own table.
#[tauri::command]
#[specta::specta]
pub fn connect_install(id: String) -> Result<(), String> {
    let url = def(&id)?.install;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("cannot open the browser: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("opening the browser is only implemented on Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_settings_keep_other_servers_and_refuse_commented_files() {
        let dir = std::env::temp_dir().join(format!("beryl-connect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("mcp.json");
        std::fs::write(&p, r#"{"mcpServers":{"other":{"command":"x"}},"theme":"dark"}"#).unwrap();
        let args = vec!["mcp".to_owned(), "--client".to_owned(), "cursor".to_owned()];
        set_json("cursor", &p, Some(entry("cursor", "C:/Beryl/beryl.exe", &args))).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["beryl"]["args"][2], "cursor");
        assert!(configured("cursor", &p));
        assert!(dir.join("mcp.json.beryl-bak").exists(), "the previous file is kept");
        set_json("cursor", &p, None).unwrap();
        assert!(!configured("cursor", &p));
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["other"]["command"], "x");

        let z = dir.join("settings.json");
        std::fs::write(&z, "{\n  // my font\n  \"buffer_font_size\": 15\n}\n").unwrap();
        let err = set_json("cursor", &z, Some(json!({}))).unwrap_err();
        assert!(err.contains("comments"), "{err}");
        assert!(std::fs::read_to_string(&z).unwrap().contains("// my font"), "a commented file is left alone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_toml_gets_one_beryl_table_and_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("beryl-connect-toml-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.toml");
        std::fs::write(&p, "model = \"gpt\"\n\n[mcp_servers.beryl]\ncommand = \"old\"\n\n[mcp_servers.other]\ncommand = \"o\"\n").unwrap();
        let args = vec!["mcp".to_owned(), "--client".to_owned(), "codex".to_owned()];
        set_toml(&p, Some(&toml_entry("C:\\Beryl\\beryl.exe", &args))).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(t.matches("[mcp_servers.beryl]").count(), 1);
        assert!(!t.contains("\"old\"") && t.contains("C:\\\\Beryl\\\\beryl.exe") && t.contains("[mcp_servers.other]") && t.starts_with("model"));
        set_toml(&p, None).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(!t.contains("beryl") && t.contains("[mcp_servers.other]"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_that_name_beryl_count_as_connected_without_a_key() {
        let home = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();
        let mcp = Mcp::new(cfg.path().to_path_buf());
        let d = def("cursor").unwrap();
        assert_eq!(status(&mcp, d, Some(home.path())).state, State::Off);
        // Set up by hand, or by another harness: no key from Beryl, the entry is there.
        let p = config_path("cursor", home.path()).unwrap();
        let args = vec!["mcp".to_owned()];
        set_json("cursor", &p, Some(entry("cursor", "C:/Beryl/beryl.exe", &args))).unwrap();
        assert!(!mcp.has_token("cursor"));
        assert_eq!(status(&mcp, d, Some(home.path())).state, State::Ready);
    }

    #[test]
    fn comments_are_stripped_outside_strings_only() {
        let s = strip_comments("{\"a\": \"http://x\" /* c */, // d\n\"b\": 1}");
        assert_eq!(serde_json::from_str::<Value>(&s).unwrap()["a"], "http://x");
    }

    #[test]
    fn goat_and_generic_stdio_provide_command_bin_args_and_note() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".goat")).unwrap();
        let cfg = tempfile::tempdir().unwrap();
        let mcp = Mcp::new(cfg.path().to_path_buf());
        let goat = status(&mcp, def("goat").unwrap(), Some(home.path()));
        assert!(goat.installed, "detects ~/.goat folder");
        assert_eq!(goat.method, Method::Manual);
        assert!(!goat.command_bin.is_empty());
        assert_eq!(goat.command_args[0], "mcp");
        assert!(goat.note.as_deref().unwrap_or("").contains("Applies to new threads started after saving"));
        assert!(goat.snippet.contains("\"mcpServers\""));

        let stdio = status(&mcp, def("stdio").unwrap(), Some(home.path()));
        assert!(stdio.installed, "generic stdio card is always available");
        assert_eq!(stdio.command_args, vec!["mcp".to_owned()]);
        assert!(stdio.snippet.contains("\"mcpServers\""));
    }
}
