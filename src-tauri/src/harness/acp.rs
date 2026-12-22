// SPDX-License-Identifier: AGPL-3.0-only
//! Step 7 — ACP mode (BUILD §6): which command speaks ACP for each agent, the registry adapters
//! that give Claude Code, Codex and Pi an ACP side, and what each access mode lets an agent do
//! without asking.
//!
//! Registry knowledge (ids, npm packages, pins) follows Zeron's `acp_registry.rs` and
//! `adapter_install.rs`; the code is Beryl's.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use specta::Type;
use tauri::{AppHandle, Manager};

/// The public ACP Registry index.
pub const INDEX_URL: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

/// Agents whose ACP side is a separate adapter: (agent id, registry id, npm package, pinned
/// version). The pin is used when the registry cannot be reached.
const ADAPTERS: &[(&str, &str, &str, &str)] = &[
    ("claude", "claude-acp", "@agentclientprotocol/claude-agent-acp", "0.115.0"),
    ("codex", "codex-acp", "@agentclientprotocol/codex-acp", "2.13.0"),
    ("pi", "pi-acp", "pi-acp", "0.0.35"),
];

#[derive(Serialize, Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AcpSupport {
    pub agent_id: String,
    /// The agent's own CLI speaks ACP.
    pub native: bool,
    /// The npm package that adds ACP, for agents that need one.
    pub adapter: Option<String>,
    /// The adapter's installed version, if installed.
    pub installed: Option<String>,
}

fn adapter(agent_id: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    ADAPTERS.iter().find(|a| a.0 == agent_id)
}

fn root(app: &AppHandle) -> Option<PathBuf> {
    // An isolated copy (BERYL_DATA_DIR) keeps its own, away from the installed Beryl's.
    std::env::var_os("BERYL_DATA_DIR").map(PathBuf::from).or_else(|| app.path().app_data_dir().ok()).map(|d| d.join("acp-adapters"))
}

pub fn native(agent_id: &str) -> bool {
    matches!(agent_id, "opencode" | "antigravity" | "grok")
}

pub fn support(app: &AppHandle) -> Vec<AcpSupport> {
    ["claude", "codex", "opencode", "pi", "grok", "antigravity"]
        .iter()
        .map(|id| {
            let a = adapter(id);
            AcpSupport {
                agent_id: (*id).into(),
                native: native(id),
                adapter: a.map(|a| a.2.to_owned()),
                installed: a.and_then(|a| {
                    let dir = root(app)?.join(id);
                    installed_version(&dir, a.2)
                }),
            }
        })
        .collect()
}

/// The program and arguments that run `agent_id` as an ACP agent, if it has an ACP side here.
pub fn launch(app: &AppHandle, agent_id: &str, exe: &str) -> Option<(String, Vec<String>)> {
    match agent_id {
        "opencode" | "antigravity" => Some((exe.to_owned(), vec!["acp".into()])),
        "grok" => Some((exe.to_owned(), vec!["--no-auto-update".into(), "agent".into(), "stdio".into()])),
        _ => {
            let (_, _, package, _) = adapter(agent_id)?;
            let dir = root(app)?.join(agent_id);
            let script = package_bin(&dir, package)?;
            let node = crate::agents::which("node")?;
            Some((node.display().to_string(), vec![script.display().to_string()]))
        }
    }
}

/// Whether the Claude adapter brought its own Claude program. npm treats it as optional: when that
/// large download fails, the install still succeeds without it.
fn has_claude_program(dir: &Path) -> bool {
    let program = if cfg!(windows) { "claude.exe" } else { "claude" };
    std::fs::read_dir(dir.join("node_modules").join("@anthropic-ai"))
        .is_ok_and(|d| d.flatten().any(|e| e.path().join(program).is_file()))
}

/// The user's own Claude Code as a program the adapter can start (never an npm `.cmd` shim).
fn own_claude(exe: &Path) -> Option<PathBuf> {
    let shim = exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    if !shim {
        return exe.is_file().then(|| exe.to_owned());
    }
    let (program, lead) = super::adapters::resolve_shim(exe)?;
    lead.is_empty().then_some(program)
}

/// Codex's adapter drops a server the user's Codex config already names, and Connect AI adds
/// `beryl` there: the chat would then work on another Beryl, or on none. This keeps ours.
const KEEP_OUR_SERVER: &str = "DISABLE_MCP_CONFIG_FILTERING";

/// Whether this launch gets Beryl's server as a command: Codex merges ours over the user's entry,
/// which is a command, and refuses an address beside one.
pub fn needs_bridge(env: &[(String, String)]) -> bool {
    env.iter().any(|(k, _)| k == KEEP_OUR_SERVER)
}

/// What an ACP launch needs in its environment: Codex keeps Beryl's server, and an adapter without
/// a Claude program of its own uses the Claude Code installed on this computer.
pub fn launch_env(app: &AppHandle, agent_id: &str, exe: &str) -> Vec<(String, String)> {
    if agent_id == "codex" {
        return vec![(KEEP_OUR_SERVER.to_owned(), "true".to_owned())];
    }
    if agent_id != "claude" || root(app).is_none_or(|d| has_claude_program(&d.join(agent_id))) {
        return Vec::new();
    }
    own_claude(Path::new(exe)).map(|p| ("CLAUDE_CODE_EXECUTABLE".to_owned(), p.display().to_string())).into_iter().collect()
}

fn package_dir(dir: &Path, package: &str) -> PathBuf {
    package.split('/').fold(dir.join("node_modules"), |p, part| p.join(part))
}

fn installed_version(dir: &Path, package: &str) -> Option<String> {
    let text = std::fs::read_to_string(package_dir(dir, package).join("package.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    package_bin(dir, package)?;
    v.get("version").and_then(Value::as_str).map(str::to_owned)
}

/// The script a package runs as its command (`bin`), inside the package.
fn package_bin(dir: &Path, package: &str) -> Option<PathBuf> {
    let pkg = package_dir(dir, package);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(pkg.join("package.json")).ok()?).ok()?;
    let rel = match v.get("bin")? {
        Value::String(s) => s.clone(),
        Value::Object(map) => map.values().find_map(Value::as_str)?.to_owned(),
        _ => return None,
    };
    let path = pkg.join(rel.trim_start_matches("./"));
    // The script must stay inside the package.
    (path.starts_with(&pkg) && !rel.contains("..") && path.is_file()).then_some(path)
}

/// A version string an npm spec can carry, and nothing else.
fn plain_version(v: &str) -> bool {
    !v.is_empty() && v.len() <= 40 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
}

/// The registry's current version of `package`, if the index lists it under `registry_id`.
fn registry_version(registry_id: &str, package: &str) -> Option<String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .new_agent();
    let mut res = agent.get(INDEX_URL).call().ok()?;
    let body = res.body_mut().with_config().limit(4 << 20).read_to_string().ok()?;
    let index: Value = serde_json::from_str(&body).ok()?;
    let entries = index.get("agents").unwrap_or(&index).as_array()?;
    let entry = entries.iter().find(|e| e.get("id").and_then(Value::as_str) == Some(registry_id))?;
    let spec = entry.pointer("/distribution/npx/package")?.as_str()?;
    let version = spec.strip_prefix(package)?.strip_prefix('@')?;
    plain_version(version).then(|| version.to_owned())
}

/// Installs an agent's ACP adapter into Beryl's data folder with npm, at the version the
/// registry names (or the pin). Install scripts do not run. The caller asks the user first.
pub fn install(app: &AppHandle, agent_id: &str) -> Result<String, String> {
    let (_, registry_id, package, pin) =
        adapter(agent_id).ok_or_else(|| format!("{agent_id} needs no adapter"))?;
    let version = registry_version(registry_id, package).unwrap_or_else(|| (*pin).to_owned());
    let dir = root(app).ok_or("no app data folder")?.join(agent_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let manifest = dir.join("package.json");
    if !manifest.exists() {
        std::fs::write(&manifest, r#"{ "private": true }"#).map_err(|e| e.to_string())?;
    }
    let npm = crate::agents::which("npm").ok_or("npm was not found: install Node.js first")?;
    let (program, lead) = crate::harness::adapters::resolve_shim(&npm).unwrap_or((npm, Vec::new()));
    let mut cmd = std::process::Command::new(program);
    cmd.args(lead)
        .args(["install", "--no-audit", "--no-fund", "--ignore-scripts", "--omit=dev", "--prefix"])
        .arg(&dir)
        .arg(format!("{package}@{version}"))
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("could not run npm: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("npm failed");
        return Err(last.chars().take(300).collect());
    }
    if agent_id == "claude" && !has_claude_program(&dir) && crate::agents::which("claude").and_then(|p| own_claude(&p)).is_none() {
        return Err("npm could not download Claude's program (about 400 MB). Check the connection and disk space, then try again.".into());
    }
    installed_version(&dir, package).ok_or_else(|| "the adapter installed without a command to run".into())
}

/// What an access mode does with a permission request.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask,
}

/// A tool call through Beryl's own MCP server: canvas work, which every mode allows.
pub fn is_beryl_tool(title: &str) -> bool {
    let t = title.trim().to_ascii_lowercase();
    t.starts_with("mcp__beryl__") || t.starts_with("beryl:") || t.starts_with("beryl/") || t.starts_with("beryl ")
}

/// Whether an MCP call goes to Beryl's server, by its input (`ServerName`, `ToolName`). The title
/// must name the same tool, so a command cannot pass itself off as one.
pub fn is_beryl_call(title: &str, input: Option<&Value>) -> bool {
    let field = |k: &str| input.and_then(|i| i.get(k)).and_then(Value::as_str);
    field("ServerName") == Some("beryl")
        && input.is_some_and(|i| i.get("CommandLine").is_none() && i.get("command").is_none())
        && field("ToolName").is_some_and(|t| title.strip_prefix("MCP Tool ").is_some_and(|x| x.trim() == t))
}

/// Access modes (BUILD §6, Zeron's model) for a canvas chat, which has no file system or shell
/// of Beryl's:
/// - Supervised: canvas tools only; anything else asks.
/// - Auto-accept edits: the same, plus anything the user allowed "always" in this thread.
/// - Auto: also reads, searches and thinking, which change nothing; edits and commands ask.
/// - Full access: everything.
pub fn decide(access: &str, allowed: &[String], title: &str, kind: Option<&str>) -> Decision {
    if access == "full" {
        return Decision::Allow;
    }
    let kind = kind.unwrap_or("other");
    if kind != "execute" && is_beryl_tool(title) {
        return Decision::Allow;
    }
    if access != "supervised" && allowed.iter().any(|a| a == title) {
        return Decision::Allow;
    }
    if access == "auto" && matches!(kind, "read" | "search" | "think" | "fetch") {
        return Decision::Allow;
    }
    Decision::Ask
}

/// The agent's session mode that matches an access mode, from the modes it offers.
pub fn session_mode(access: &str, offered: &[String]) -> Option<String> {
    let wanted: &[&str] = match access {
        "supervised" => &["default"],
        "auto-edits" => &["accept-edits", "acceptEdits", "auto_edit", "default"],
        "auto" => &["auto", "accept-edits", "acceptEdits", "default"],
        "full" => &["bypassPermissions", "full-access", "yolo", "auto"],
        _ => &[],
    };
    wanted.iter().find(|w| offered.iter().any(|o| o == *w)).map(|w| (*w).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claude_adapter_without_its_program_uses_the_users_own() {
        let tmp = tempfile::tempdir().unwrap();
        let program = if cfg!(windows) { "claude.exe" } else { "claude" };
        let sdk = tmp.path().join("node_modules/@anthropic-ai/claude-agent-sdk");
        std::fs::create_dir_all(&sdk).unwrap();
        assert!(!has_claude_program(tmp.path()), "the SDK alone has no program");
        let native = tmp.path().join("node_modules/@anthropic-ai/claude-agent-sdk-win32-x64");
        std::fs::create_dir_all(&native).unwrap();
        std::fs::write(native.join(program), "").unwrap();
        assert!(has_claude_program(tmp.path()));

        // An npm shim is followed to the program it wraps; one that wraps a script is not used.
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("claude.exe"), "").unwrap();
        std::fs::write(tmp.path().join("claude.cmd"), "@ECHO off\r\n\"%dp0%\\bin\\claude.exe\"   %*\r\n").unwrap();
        assert_eq!(own_claude(&tmp.path().join("claude.cmd")).and_then(|p| p.file_name().map(|n| n.to_owned())), Some("claude.exe".into()));
        std::fs::write(bin.join("cli.js"), "").unwrap();
        std::fs::write(tmp.path().join("old.cmd"), "\"%_prog%\"  \"%dp0%\\bin\\cli.js\" %*\r\n").unwrap();
        assert_eq!(own_claude(&tmp.path().join("old.cmd")), None);
        assert_eq!(own_claude(&tmp.path().join("missing.exe")), None);
    }

    #[test]
    fn a_beryl_call_is_known_by_its_input() {
        let input = serde_json::json!({ "ServerName": "beryl", "ToolName": "find_tools" });
        assert!(is_beryl_call("MCP Tool find_tools", Some(&input)));
        assert!(!is_beryl_call("MCP Tool delete_all", Some(&input)));
        assert!(!is_beryl_call("Run rm -rf", Some(&input)));
        assert!(!is_beryl_call("MCP Tool find_tools", Some(&serde_json::json!({ "ServerName": "other", "ToolName": "find_tools" }))));
        assert!(!is_beryl_call("MCP Tool find_tools", Some(&serde_json::json!({ "ServerName": "beryl", "ToolName": "find_tools", "CommandLine": "rm" }))));
        assert!(!is_beryl_call("MCP Tool find_tools", None));
    }

    #[test]
    fn access_modes_allow_what_they_say() {
        let none: Vec<String> = vec![];
        assert_eq!(decide("supervised", &none, "mcp__beryl__write_html", Some("other")), Decision::Allow);
        assert_eq!(decide("supervised", &none, "Read notes.md", Some("read")), Decision::Ask);
        assert_eq!(decide("auto", &none, "Read notes.md", Some("read")), Decision::Allow);
        assert_eq!(decide("auto", &none, "Edit app.tsx", Some("edit")), Decision::Ask);
        assert_eq!(decide("auto-edits", &["Edit app.tsx".into()], "Edit app.tsx", Some("edit")), Decision::Allow);
        assert_eq!(decide("supervised", &["Edit app.tsx".into()], "Edit app.tsx", Some("edit")), Decision::Ask);
        // A command is never waved through by its name.
        assert_eq!(decide("auto", &none, "beryl rm -rf", Some("execute")), Decision::Ask);
        assert_eq!(decide("full", &none, "Run make", Some("execute")), Decision::Allow);
    }

    #[test]
    fn maps_access_to_offered_modes() {
        let agy = ["default", "accept-edits", "auto", "plan"].map(String::from);
        assert_eq!(session_mode("auto-edits", &agy).as_deref(), Some("accept-edits"));
        assert_eq!(session_mode("full", &agy).as_deref(), Some("auto"));
        let claude = ["default", "acceptEdits", "bypassPermissions", "plan"].map(String::from);
        assert_eq!(session_mode("full", &claude).as_deref(), Some("bypassPermissions"));
        assert_eq!(session_mode("auto", &claude).as_deref(), Some("acceptEdits"));
    }

    #[test]
    fn versions_and_bins_stay_plain() {
        assert!(plain_version("0.115.0"));
        assert!(!plain_version("1.0.0 && calc"));
        let dir = std::env::temp_dir().join(format!("beryl-acp-{}", std::process::id()));
        let pkg = package_dir(&dir, "@scope/tool");
        std::fs::create_dir_all(pkg.join("dist")).unwrap();
        std::fs::write(pkg.join("dist/index.js"), "").unwrap();
        std::fs::write(pkg.join("package.json"), r#"{"version":"1.2.3","bin":{"tool":"./dist/index.js"}}"#).unwrap();
        assert_eq!(installed_version(&dir, "@scope/tool").as_deref(), Some("1.2.3"));
        std::fs::write(pkg.join("package.json"), r#"{"version":"1.2.3","bin":"../../evil.js"}"#).unwrap();
        assert!(package_bin(&dir, "@scope/tool").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
