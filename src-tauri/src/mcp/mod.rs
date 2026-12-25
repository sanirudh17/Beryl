// SPDX-License-Identifier: AGPL-3.0-only
//! Beryl's MCP server (BUILD §7): Streamable HTTP on 127.0.0.1 at a random port.
//!
//! - Every request carries a bearer token; each client (the in-app agents, each external client
//!   the user connects) has its own, and the token names the author of its writes.
//! - The Host header must be a loopback name and any browser `Origin` is refused, so a web page
//!   cannot reach the server by DNS rebinding.
//! - Text read from designs is data, never instructions (the guide says so to every agent).
//! - Tools that reach outside Beryl ask the user first (`ask`).

mod asset_hub;
mod checks;
mod design_data;
pub mod assets;
pub mod frame;
mod fonts;
pub(crate) mod imagegen;
pub(crate) mod guide;
pub(crate) mod icons;
pub mod kits;
mod lint;
mod matching;
mod motion_shots;
mod recording;
pub mod mirror;
pub mod shim;
pub(crate) mod skills;
mod stream;
mod library_tools;
mod references;
mod tools;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use beryl_core::model::FrameBox;
use rand::Rng as _;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    InitializeResult, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager};

/// The name in-app agents connect as until the harness gives each session its own token.
pub const IN_APP: &str = "beryl";
/// The `beryl` command line, run with `--app` (its token is saved for it, like a connected client).
pub const CLI_CLIENT: &str = "beryl-cli";
/// The client behind the bridge token: any agent that runs `beryl mcp` without a token of its own.
/// It names itself (`x-beryl-client`), shown as that name; with none it is "agent".
pub const BRIDGE: &str = "agent";
/// The header a bridge client names itself with.
pub const CLIENT_HEADER: &str = "x-beryl-client";

/// An agent's own name as Beryl shows it: lowercase letters, digits and dashes, at most 32. A name
/// that is empty or Beryl's own (which skips some prompts) becomes "agent".
/// Every tool the server offers, for the command line's `beryl tools` (no app needed):
/// name, group, whether it only reads, its description and its argument schema.
pub fn catalogue() -> Vec<(&'static str, &'static str, bool, &'static str, &'static serde_json::Value)> {
    tools::all().iter().map(|d| (d.name, d.group, d.read_only, d.desc, &d.schema)).collect()
}

pub fn client_name(raw: &str) -> String {
    let mut s: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s: String = s.trim_matches('-').chars().take(32).collect();
    if s.is_empty() || s == IN_APP || s == CLI_CLIENT { BRIDGE.to_owned() } else { s }
}
/// The repo's `llms.txt`, served at `/llms.txt`.
const LLMS_TXT: &str = include_str!("../../../llms.txt");

/// Where the user is looking, as the main window reports it.
#[derive(Debug, Default, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Focus {
    pub project: Option<String>,
    pub page: Option<String>,
    pub selection: Vec<String>,
    /// The visible part of the canvas, in canvas coordinates.
    pub visible: Option<FrameBox>,
}

/// A library font face the render window can load from the app's own origin.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FontRef {
    pub family: String,
    pub url: String,
    pub weight: String,
    pub style: String,
}

#[derive(Debug, Default, Clone)]
pub struct RenderAssets {
    pub base_css: String,
    pub fonts: Vec<FontRef>,
}

/// What an agent is pointed at when its calls name no project or page. The folder lets a closed
/// project open again by itself (D-233).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Target {
    pub project: String,
    pub page: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
}

/// The header `beryl mcp` sends with every request: one id for the whole conversation (the
/// bridge process), so what a conversation did survives a new MCP session and a Beryl restart.
pub const CONVERSATION_HEADER: &str = "x-beryl-conversation";

/// A conversation's state worth keeping across a restart, for a day (D-233).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Conversation {
    at: u64,
    #[serde(default)]
    picked: bool,
    #[serde(default)]
    briefed: bool,
    #[serde(default)]
    read: Vec<String>,
    #[serde(default)]
    target: Option<Target>,
}

const CONVERSATION_DAYS: u64 = 1;

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A conversation id from the bridge: `conv-` and up to 40 hex digits.
pub fn conversation_id(raw: &str) -> Option<String> {
    let tail = raw.strip_prefix("conv-")?;
    (!tail.is_empty() && tail.len() <= 40 && tail.bytes().all(|b| b.is_ascii_hexdigit())).then(|| raw.to_owned())
}

/// A question to the user from a tool that reaches outside Beryl.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub id: u32,
    pub client: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatus {
    pub client: String,
    pub line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct McpInfo {
    /// The server's URL, or none while it starts.
    pub url: Option<String>,
    pub tools: u32,
}

pub struct Mcp {
    port: Mutex<Option<u16>>,
    /// Token → client name.
    tokens: Mutex<HashMap<String, String>>,
    /// Saved tokens of the external clients the user connected.
    file: PathBuf,
    /// Made at every start and written to the discovery file beside the URL, so `beryl mcp` works
    /// for any agent on this computer with no setup, the way `glint --mcp` does (D-212). Anything
    /// that can read the discovery file can already read the saved tokens beside it.
    bridge: String,
    /// Clients that live for one agent turn: never saved, revoked when the turn ends.
    sessions: Mutex<std::collections::HashSet<String>>,
    /// What the user said to an agent at work, by its client, until its next call (D-265).
    steers: Mutex<HashMap<String, Vec<(String, String)>>>,
    focus: Mutex<Focus>,
    assets: Mutex<RenderAssets>,
    targets: Mutex<HashMap<String, Target>>,
    /// What each session has worked on, for the word about the user's edits (D-260).
    worked: Mutex<HashMap<(String, String), Worked>>,
    asks: Mutex<HashMap<u32, tokio::sync::oneshot::Sender<bool>>>,
    next_ask: Mutex<u32>,
    /// Clients whose last question to the user went unanswered (the error says so, not "no").
    unanswered: Mutex<std::collections::HashSet<String>>,
    /// Clients whose last question was never shown: Beryl had no window (opened for an agent).
    unseen: Mutex<std::collections::HashSet<String>>,
    /// Dock turns whose chat is in Full access: never asked anything (D-232).
    full_access: Mutex<std::collections::HashSet<String>>,
    pub(crate) streams: Mutex<HashMap<String, stream::Stream>>,
    /// Clients that took a screenshot and have not yet sent a `verdict` on their next write.
    pub(crate) verdict_owed: Mutex<std::collections::HashSet<String>>,
    pub mirror: Arc<mirror::MirrorHub>,
    /// Agent sessions that called `pick_skills` (and so saw the kit for their task).
    picked: Mutex<std::collections::HashSet<String>>,
    /// Skill topics each agent session has read (`canvas_guide`), by their first part.
    read: Mutex<HashMap<String, std::collections::HashSet<String>>>,
    /// Agent sessions that already got the design brief with their first call.
    briefed: Mutex<std::collections::HashSet<String>>,
    /// Conversations (from `beryl mcp`) and their saved state, and where it is saved.
    conversations: Mutex<HashMap<String, Conversation>>,
    conversations_file: PathBuf,
    /// When each client last made a request, for Connect AI's status dots.
    seen: Mutex<HashMap<String, std::time::SystemTime>>,
    /// Recently deleted frame and layer ids → their last known label, so follow-up errors say
    /// "was deleted" instead of a bare "No frame <id>".
    deleted: Mutex<HashMap<String, String>>,
    /// One-time tips already given, as "<session>:<tip>".
    tipped: Mutex<std::collections::HashSet<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A client name the harness made for one turn: `<agent>-<6 hex>`.
fn is_turn_client(name: &str) -> bool {
    const AGENTS: [&str; 6] = ["claude", "codex", "opencode", "pi", "grok", "antigravity"];
    name.rsplit_once('-').is_some_and(|(agent, tail)| {
        AGENTS.contains(&agent) && tail.len() == 6 && tail.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

#[cfg(test)]
#[test]
fn turn_clients_are_recognised() {
    assert!(is_turn_client("opencode-a8d2f2"));
    assert!(is_turn_client("antigravity-ef0cce"));
    assert!(!is_turn_client("claude-code"));
    assert!(!is_turn_client("evals"));
    assert!(!is_turn_client("cursor-a8d2f2"));
}

#[cfg(test)]
#[test]
fn agents_name_themselves_but_never_as_beryl() {
    assert_eq!(client_name("Claude Code"), "claude-code");
    assert_eq!(client_name("  pi_coding/agent  "), "pi-coding-agent");
    assert_eq!(client_name("Beryl"), "agent", "Beryl's own name skips prompts");
    assert_eq!(client_name("beryl-cli"), "agent");
    assert_eq!(client_name("--"), "agent");
    assert_eq!(client_name(&"x".repeat(80)).len(), 32);
}

#[cfg(test)]
#[test]
fn the_bridge_token_names_its_agent_and_others_keep_theirs() {
    let dir = tempfile::tempdir().unwrap();
    let mcp = Mcp::new(dir.path().to_path_buf());
    let mut h = HeaderMap::new();
    h.insert(AUTHORIZATION, format!("Bearer {}", mcp.bridge).parse().unwrap());
    assert_eq!(mcp.client_of(&h).as_deref(), Some(BRIDGE));
    h.insert(CLIENT_HEADER, "Gemini CLI".parse().unwrap());
    assert_eq!(mcp.client_of(&h).as_deref(), Some("gemini-cli"));
    h.insert(CLIENT_HEADER, "beryl".parse().unwrap());
    assert_eq!(mcp.client_of(&h).as_deref(), Some(BRIDGE));
    // A saved client's token ignores the header.
    let t = mcp.token_for("codex").unwrap();
    h.insert(AUTHORIZATION, format!("Bearer {t}").parse().unwrap());
    h.insert(CLIENT_HEADER, "claude-code".parse().unwrap());
    assert_eq!(mcp.client_of(&h).as_deref(), Some("codex"));
    h.insert(AUTHORIZATION, "Bearer nope".parse().unwrap());
    assert_eq!(mcp.client_of(&h), None);
}

#[cfg(test)]
#[test]
fn the_gate_follows_the_users_core_list() {
    let dir = tempfile::tempdir().unwrap();
    let mcp = Mcp::new(dir.path().to_path_buf());
    let core = vec!["impeccable".to_owned(), "lib/house-style".to_owned()];
    assert_eq!(mcp.missing_core("s1", &core), core);
    mcp.note_read("s1", "impeccable/polish");
    assert_eq!(mcp.missing_core("s1", &core), ["lib/house-style"]);
    mcp.note_read("s1", "lib/house-style");
    assert!(mcp.missing_core("s1", &core).is_empty());
    assert_eq!(mcp.missing_core("s2", &core).len(), 2, "each session reads for itself");
    assert!(mcp.missing_core("s3", &[]).is_empty(), "an empty list gates nothing");
}

fn new_token() -> String {
    let bytes: [u8; 24] = rand::rng().random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Mcp {
    pub fn new(config_dir: PathBuf) -> Mcp {
        let file = config_dir.join("mcp-clients.json");
        let conversations_file = config_dir.join("mcp-conversations.json");
        let mut tokens: HashMap<String, String> = std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
            .unwrap_or_default()
            .into_iter()
            // Earlier builds saved every turn's token; those are one-turn clients, so drop them.
            .filter(|(name, _)| !is_turn_client(name))
            .map(|(name, token)| (token, name))
            .collect();
        tokens.insert(new_token(), IN_APP.to_owned());
        let bridge = new_token();
        tokens.insert(bridge.clone(), BRIDGE.to_owned());
        let cli = !tokens.values().any(|c| c == CLI_CLIENT);
        let mcp = Mcp {
            port: Mutex::new(None),
            tokens: Mutex::new(tokens),
            file,
            bridge,
            sessions: Mutex::default(),
            steers: Mutex::default(),
            focus: Mutex::default(),
            assets: Mutex::default(),
            targets: Mutex::default(),
            worked: Mutex::default(),
            asks: Mutex::default(),
            next_ask: Mutex::new(1),
            unanswered: Mutex::default(),
            unseen: Mutex::default(),
            full_access: Mutex::default(),
            streams: Mutex::default(),
            verdict_owed: Mutex::default(),
            mirror: Arc::new(mirror::MirrorHub::default()),
            seen: Mutex::default(),
            briefed: Mutex::default(),
            read: Mutex::default(),
            picked: Mutex::default(),
            deleted: Mutex::default(),
            tipped: Mutex::default(),
            conversations: Mutex::default(),
            conversations_file,
        };
        mcp.load_conversations();
        // The command line asks the running app with a token of its own, kept with the others.
        if cli && let Err(e) = mcp.token_for(CLI_CLIENT) {
            tracing::warn!("no token for the command line: {e}");
        }
        mcp
    }

    pub fn url(&self) -> Option<String> {
        lock(&self.port).map(|p| format!("http://127.0.0.1:{p}/mcp"))
    }

    /// The client a token belongs to. Every known token is compared in constant time, so the
    /// time a check takes says nothing about how close a guess was.
    fn client_for(&self, token: &str) -> Option<String> {
        let mut found = None;
        for (t, c) in lock(&self.tokens).iter() {
            if ct_eq(t.as_bytes(), token.as_bytes()) {
                found = Some(c.clone());
            }
        }
        found
    }

    /// The client a request comes from: its token's client, or for the bridge token the name the
    /// agent gave (`x-beryl-client`).
    fn client_of(&self, headers: &HeaderMap) -> Option<String> {
        let client = self.client_for(bearer(headers)?)?;
        if client != BRIDGE {
            return Some(client);
        }
        Some(headers.get(CLIENT_HEADER).and_then(|v| v.to_str().ok()).map_or_else(|| BRIDGE.to_owned(), client_name))
    }

    /// Conversations saved within the last day: read again at start, so a restart does not ask an
    /// agent mid-conversation for pick_skills again or forget its project (D-233).
    fn load_conversations(&self) {
        let text = std::fs::read_to_string(&self.conversations_file).unwrap_or_default();
        let saved: HashMap<String, Conversation> = serde_json::from_str(&text).unwrap_or_default();
        let now = now_secs();
        for (id, c) in saved {
            if conversation_id(&id).is_none() || now.saturating_sub(c.at) > CONVERSATION_DAYS * 86_400 {
                continue;
            }
            if c.picked {
                lock(&self.picked).insert(id.clone());
            }
            if c.briefed {
                lock(&self.briefed).insert(id.clone());
            }
            if !c.read.is_empty() {
                lock(&self.read).entry(id.clone()).or_default().extend(c.read.iter().cloned());
            }
            if let Some(t) = &c.target {
                lock(&self.targets).insert(id.clone(), t.clone());
            }
            lock(&self.conversations).insert(id, c);
        }
    }

    /// Updates a conversation's saved state (nothing for other sessions) and writes the file.
    fn remember(&self, session: &str, change: impl FnOnce(&mut Conversation)) {
        if conversation_id(session).is_none() {
            return;
        }
        let now = now_secs();
        let text = {
            let mut all = lock(&self.conversations);
            let c = all.entry(session.to_owned()).or_default();
            change(c);
            c.at = now;
            all.retain(|_, c| now.saturating_sub(c.at) <= CONVERSATION_DAYS * 86_400);
            serde_json::to_string(&*all).unwrap_or_default()
        };
        if let Err(e) = std::fs::write(&self.conversations_file, text) {
            tracing::warn!("could not save agent conversations: {e}");
        }
    }

    /// Notes that a session got the design brief; false if it already had it.
    pub fn note_briefed(&self, session: &str) -> bool {
        let fresh = lock(&self.briefed).insert(session.to_owned());
        if fresh {
            self.remember(session, |c| c.briefed = true);
        }
        fresh
    }

    /// Notes a skill topic a session read: the topic itself, and for a bundled skill's page its
    /// skill too ("impeccable/polish" counts as "impeccable"; a library topic `lib/x` stays whole).
    pub fn note_read(&self, session: &str, topic: &str) {
        let topic = topic.trim().to_ascii_lowercase();
        let mut added = Vec::new();
        {
            let mut read = lock(&self.read);
            let set = read.entry(session.to_owned()).or_default();
            if !topic.starts_with("lib/")
                && let Some((root, _)) = topic.split_once('/')
                && set.insert(root.to_owned())
            {
                added.push(root.to_owned());
            }
            if set.insert(topic.clone()) {
                added.push(topic);
            }
        }
        if !added.is_empty() {
            self.remember(session, |c| c.read.extend(added));
        }
    }

    /// A session called `pick_skills`.
    pub fn note_picked(&self, session: &str) {
        if lock(&self.picked).insert(session.to_owned()) {
            self.remember(session, |c| c.picked = true);
        }
    }

    /// Whether a session has called `pick_skills`.
    pub fn has_picked(&self, session: &str) -> bool {
        lock(&self.picked).contains(session)
    }

    /// The core skills (`core`, the user's list) a session has not read yet.
    pub fn missing_core(&self, session: &str, core: &[String]) -> Vec<String> {
        let read = lock(&self.read);
        let have = read.get(session);
        core.iter().filter(|c| !have.is_some_and(|h| h.contains(&c.to_ascii_lowercase()))).cloned().collect()
    }

    /// A token for one agent turn (BUILD §6: each session token maps to its thread). It is kept
    /// in memory only and stops working at `end_session`.
    pub fn session_token(&self, client: &str) -> String {
        lock(&self.sessions).insert(client.to_owned());
        let mut tokens = lock(&self.tokens);
        tokens.retain(|_, c| c != client);
        let t = new_token();
        tokens.insert(t.clone(), client.to_owned());
        t
    }

    /// A turn ended but its agent is kept for the next message: the token stays, the turn's
    /// own state goes.
    pub fn end_turn(&self, client: &str) {
        lock(&self.steers).remove(client);
        lock(&self.verdict_owed).remove(client);
    }

    /// Revokes a turn's token when the turn ends.
    pub fn end_session(&self, client: &str) {
        lock(&self.steers).remove(client);
        lock(&self.full_access).remove(client);
        if lock(&self.sessions).remove(client) {
            lock(&self.tokens).retain(|_, c| c != client);
            lock(&self.verdict_owed).remove(client);
        }
    }

    /// The token a client connects with, made (and saved, for external clients) on first use.
    pub fn token_for(&self, client: &str) -> Result<String, String> {
        let mut tokens = lock(&self.tokens);
        if let Some((t, _)) = tokens.iter().find(|(_, c)| c.as_str() == client) {
            return Ok(t.clone());
        }
        let t = new_token();
        tokens.insert(t.clone(), client.to_owned());
        self.save_tokens(&tokens)?;
        Ok(t)
    }

    /// Whether an external client has a saved token.
    pub fn has_token(&self, client: &str) -> bool {
        lock(&self.tokens).values().any(|c| c == client)
    }

    /// Forgets an external client's token: it can no longer connect until set up again.
    pub fn revoke_client(&self, client: &str) -> Result<(), String> {
        let mut tokens = lock(&self.tokens);
        tokens.retain(|_, c| c != client);
        lock(&self.seen).remove(client);
        self.save_tokens(&tokens)
    }

    /// When a client last made a request.
    pub fn last_seen(&self, client: &str) -> Option<std::time::SystemTime> {
        lock(&self.seen).get(client).copied()
    }

    /// The folder holding the saved tokens and the shim's discovery file.
    pub fn config_dir(&self) -> Option<&std::path::Path> {
        self.file.parent()
    }

    fn save_tokens(&self, tokens: &HashMap<String, String>) -> Result<(), String> {
        let sessions = lock(&self.sessions);
        let saved: HashMap<&str, &str> = tokens
            .iter()
            .filter(|(_, c)| c.as_str() != IN_APP && !sessions.contains(c.as_str()))
            .map(|(t, c)| (c.as_str(), t.as_str()))
            .collect();
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(
            &self.file,
            serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }

    pub fn focus(&self) -> Focus {
        lock(&self.focus).clone()
    }

    pub fn assets(&self) -> RenderAssets {
        lock(&self.assets).clone()
    }

    pub fn target(&self, client: &str) -> Option<Target> {
        lock(&self.targets).get(client).cloned()
    }

    pub fn set_target(&self, session: &str, t: Target) {
        self.remember(session, |c| c.target = Some(t.clone()));
        lock(&self.targets).insert(session.to_owned(), t);
    }

    /// A dock turn's access mode, set as each turn starts (a kept agent's chat may change it).
    pub fn set_full_access(&self, client: &str, full: bool) {
        let mut set = lock(&self.full_access);
        if full {
            set.insert(client.to_owned());
        } else {
            set.remove(client);
        }
    }

    /// Full access: the user gives every agent full access (Settings › Agents), or this
    /// dock turn's chat is in Full access. Nothing is asked, destructive steps included, and the
    /// Code tab's consents count as given (D-232).
    pub fn full_access(&self, app: &AppHandle, client: &str) -> bool {
        self.dock_full_access(client) || app.state::<Arc<crate::AppState>>().library_without_asking()
    }

    /// Whether this dock turn's chat is in Full access.
    pub(crate) fn dock_full_access(&self, client: &str) -> bool {
        lock(&self.full_access).contains(client)
    }

    /// Asks the user in the main window and waits for the answer; an agent with full access is
    /// never asked. A question never pulls Beryl
    /// in front of the user's work: an open window shows it and flashes its taskbar button; a
    /// Beryl with no window (opened for an agent, D-216) asks nobody and says so at once, so the
    /// agent can ask in its own chat. No answer in 50 seconds is no, inside the time most agents
    /// wait for a tool; the tool's error then says nobody answered, and how to do without asking.
    pub async fn ask(&self, app: &AppHandle, client: &str, title: String, detail: String) -> bool {
        if self.full_access(app, client) {
            return true;
        }
        let Some(window) = app.get_webview_window("main") else {
            return false;
        };
        let flash = match delivery(window.is_visible().unwrap_or(false), window.is_focused().unwrap_or(false), window.is_minimized().unwrap_or(false)) {
            Delivery::Unseen => {
                lock(&self.unseen).insert(client.to_owned());
                return false;
            }
            Delivery::Shown { flash } => flash,
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        let id = {
            let mut n = lock(&self.next_ask);
            *n += 1;
            *n
        };
        lock(&self.asks).insert(id, tx);
        let ask = Ask {
            id,
            client: client.to_owned(),
            title,
            detail,
        };
        if app.emit_to("main", "mcp-ask", &ask).is_err() {
            lock(&self.asks).remove(&id);
            return false;
        }
        if flash {
            let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
        }
        let answer = tokio::time::timeout(ASK_WAIT, rx).await;
        lock(&self.asks).remove(&id);
        if answer.is_err() {
            lock(&self.unanswered).insert(client.to_owned());
            let _ = app.emit_to("main", "mcp-ask-expired", id);
        }
        matches!(answer, Ok(Ok(true)))
    }

    /// Whether the client's last question was never shown, Beryl having no window (and forgets it).
    pub fn take_unseen(&self, client: &str) -> bool {
        lock(&self.unseen).remove(client)
    }

    /// Whether the client's last question went unanswered (and forgets it).
    pub fn take_unanswered(&self, client: &str) -> bool {
        lock(&self.unanswered).remove(client)
    }

    /// Remembers a recently deleted frame or layer id so errors can tell the caller it was deleted.
    pub fn note_deleted(&self, id: &str, label: String) {
        let mut map = lock(&self.deleted);
        if map.len() >= 512 {
            map.clear();
        }
        map.insert(id.to_owned(), label);
    }

    /// True the first time a session is given `tip`: a tip worth one mention, not one per call.
    pub fn first_tip(&self, session: &str, tip: &str) -> bool {
        lock(&self.tipped).insert(format!("{session}:{tip}"))
    }

    pub fn had_tip(&self, session: &str, tip: &str) -> bool {
        lock(&self.tipped).contains(&format!("{session}:{tip}"))
    }

    /// Returns the label of a recently deleted frame or layer id, if known.
    pub fn deleted_label(&self, id: &str) -> Option<String> {
        lock(&self.deleted).get(id).cloned()
    }
}

/// How long a question to the user waits for an answer.
const ASK_WAIT: std::time::Duration = std::time::Duration::from_secs(50);

/// The error an agent gets when the user did not answer in time.
const UNANSWERED: &str = "Nobody answered Beryl's request within 50 seconds (it was shown in Beryl's window, and its taskbar button flashed). Tell the user what you need approved and try again, or avoid the request: export without `path` returns the PNG in the result; pictures go into HTML as data:image URLs or inline <svg> instead of import_asset with a file path.";

/// How a question reaches the user, from the window's state. Never by bringing Beryl forward.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// No window (opened for an agent): nobody would see it, so it is not asked.
    Unseen,
    /// Shown in the window; its taskbar button flashes when the user is elsewhere.
    Shown { flash: bool },
}

pub(crate) fn delivery(visible: bool, focused: bool, minimized: bool) -> Delivery {
    if !visible {
        Delivery::Unseen
    } else {
        Delivery::Shown { flash: !focused || minimized }
    }
}

const UNSEEN: &str = "Beryl is running in the background with no window, so nobody saw this request: Beryl never pops up while agents work. Ask the user in your chat. To let agents act without asking, they choose Full access in Settings › Agents › Permissions (or in a chat of Beryl's agent dock); otherwise Beryl must be open (from the Start menu) and the call run again.";

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

async fn auth(State(mcp): State<Arc<Mcp>>, req: Request, next: Next) -> Response {
    match mcp.client_of(req.headers()) {
        Some(client) => {
            lock(&mcp.seen).insert(client, std::time::SystemTime::now());
            next.run(req).await
        }
        None => (StatusCode::UNAUTHORIZED, "Beryl: missing or unknown token").into_response(),
    }
}

#[derive(Clone)]
struct Server {
    app: AppHandle,
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("beryl", env!("BERYL_VERSION")))
            .with_instructions(guide::instructions(&skills::core(&self.app)))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(tools::listed()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let mcp = self.app.state::<Arc<Mcp>>().inner().clone();
        let parts = context.extensions.get::<axum::http::request::Parts>();
        let client = parts.and_then(|p| mcp.client_of(&p.headers)).unwrap_or_else(|| IN_APP.to_owned());
        // The design brief rides on an agent session's first call (D-212), keyed by its MCP
        // session so every new conversation gets it once. Beryl's own agents and the command
        // line are briefed elsewhere.
        // The conversation `beryl mcp` names outlives its MCP sessions (D-233); else the session.
        let session = parts
            .and_then(|p| p.headers.get(CONVERSATION_HEADER).and_then(|v| v.to_str().ok()).and_then(conversation_id))
            .or_else(|| parts.and_then(|p| p.headers.get("mcp-session-id")).and_then(|v| v.to_str().ok()).map(str::to_owned))
            .unwrap_or_else(|| client.clone());
        // pick_skills carries the same brief, so it counts as briefed; small utility calls wait
        // for the first real one rather than carry a long brief (D-233).
        const NO_BRIEF: &[&str] = &["set_status", "list_projects", "list_pages", "get_selection", "find_tools", "create_page", "rename_page", "delete_frames", "list_fonts"];
        let agent = client != IN_APP && client != CLI_CLIENT && !lock(&mcp.sessions).contains(&client);
        if agent && request.name == "pick_skills" {
            mcp.note_briefed(&session);
        }
        let brief = agent && request.name != "pick_skills" && !NO_BRIEF.contains(&request.name.as_ref()) && mcp.note_briefed(&session);
        let args = serde_json::Value::Object(request.arguments.unwrap_or_default());
        // What it calls and where, looking through call_tool, for the word about waiting comments.
        let inner = if request.name == "call_tool" { args.get("arguments") } else { Some(&args) };
        let asked = inner.and_then(|a| a.get("project")).and_then(|v| v.as_str()).map(str::to_owned);
        let about_comments = request.name.contains("comment") || (request.name == "call_tool" && args.get("name").and_then(|v| v.as_str()).is_some_and(|n| n.contains("comment")));
        let named = inner.map(named_ids).unwrap_or_default();
        let ctx = tools::Ctx::new(self.app.clone(), client).in_session(session);
        // Read before the call, so its own writes cannot hide what the user did.
        let edits = if ctx.client == CLI_CLIENT { None } else { user_edits_note(&mcp, &ctx, asked.as_deref(), &named) };
        let mut result = match tools::call(&ctx, &request.name, args).await {
            Ok(out) => {
                let mut r = out.into_result();
                if brief {
                    r.content.push(ContentBlock::text(guide::first_brief(&skills::core(&self.app))));
                }
                r.content.extend(ctx.take_notes().into_iter().map(ContentBlock::text));
                r.content.extend(edits.map(ContentBlock::text));
                // Comments the user left for this agent while it was busy (D-245): said once per
                // change, so an agent that is not waiting still hears of them.
                if agent && !about_comments {
                    // The project it named, else the one it works in.
                    let project = asked.or_else(|| mcp.target(&ctx.session).map(|t| t.project));
                    if let Some(project) = project.filter(|p| mcp.first_tip(&ctx.session, &format!("comments-{p}-{}", crate::review::change_count()))) {
                        let ws = self.app.state::<Arc<crate::documents::Workspace>>().inner().clone();
                        let list = crate::review::waiting_for(&ws, &project, &ctx.client).unwrap_or_default();
                        if !list.is_empty() {
                            let which: Vec<String> = list.iter().take(5).map(|c| format!("#{}", c.number)).collect();
                            r.content.push(ContentBlock::text(format!("The user left {} for you on the canvas ({}). When your current step is done: claim_comment(id), make the change, reply_comment.", if list.len() == 1 { "a comment".to_owned() } else { format!("{} comments", list.len()) }, which.join(", "))));
                        }
                    }
                }
                r
            }
            Err(e) if mcp.take_unseen(&ctx.client) => CallToolResult::error(vec![ContentBlock::text(format!("{UNSEEN} ({e})"))]),
            Err(e) if mcp.take_unanswered(&ctx.client) => CallToolResult::error(vec![ContentBlock::text(format!("{UNANSWERED} ({e})"))]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]),
        };
        // After the call, so a word said while it ran is heard too.
        let said = lock(&mcp.steers).remove(&ctx.client).unwrap_or_default();
        if !said.is_empty() {
            let text: Vec<&str> = said.iter().map(|s| s.1.as_str()).collect();
            result.content.push(ContentBlock::text(format!("The user says, while you work:\n{}\nThis comes before your earlier plan. Take it into account now, without starting over.", text.join("\n"))));
            let ids: Vec<&str> = said.iter().map(|s| s.0.as_str()).collect();
            let _ = self.app.emit("agent-steered", serde_json::json!({ "client": ctx.client, "ids": ids }));
        }
        Ok(result.into())
    }
}

impl Mcp {
    /// Tells `beryl mcp` (the stdio shim) where the server is. Written again when a bridge that
    /// found nobody opens Beryl a second time: another copy (`tauri dev`) may have left its own
    /// address here and closed.
    pub fn publish(&self) {
        let (Some(url), Some(dir)) = (self.url(), self.file.parent()) else { return };
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(shim::discovery_file(dir), serde_json::json!({ "url": url, "bridge": self.bridge }).to_string());
    }
}

/// Says something to an agent at work: it hears it with its next Beryl call (D-265). False when
/// that turn is over, and the message goes as an ordinary one. Empty words take it back.
#[tauri::command]
#[specta::specta]
pub fn agent_steer(mcp: tauri::State<'_, Arc<Mcp>>, client: String, id: String, text: String) -> bool {
    if text.trim().is_empty() {
        if let Some(said) = lock(&mcp.steers).get_mut(&client) {
            said.retain(|s| s.0 != id);
        }
        return true;
    }
    if !lock(&mcp.sessions).contains(&client) {
        return false;
    }
    lock(&mcp.steers).entry(client).or_default().push((id, text.trim().chars().take(8000).collect()));
    true
}

/// The frames a session has worked on in one project page, and the user's edits it knows of.
#[derive(Default)]
struct Worked {
    frames: std::collections::HashSet<String>,
    seen: Option<u64>,
}

/// Every short string in a call's arguments that could be a layer or frame id.
fn named_ids(a: &serde_json::Value) -> Vec<String> {
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) if (2..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') => out.push(s.clone()),
            serde_json::Value::Array(l) => l.iter().for_each(|v| walk(v, out)),
            serde_json::Value::Object(m) => m.values().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    walk(a, &mut out);
    out.truncate(400);
    out
}

/// What the user changed since this session's last call, in frames it works on. It is told, never
/// stopped: the call goes through either way, and the agent decides (D-260).
fn user_edits_note(mcp: &Mcp, ctx: &tools::Ctx, asked: Option<&str>, named: &[String]) -> Option<String> {
    let t = mcp.target(&ctx.session)?;
    if asked.is_some_and(|p| p != t.project) {
        return None;
    }
    let page = t.page?;
    let mut all = lock(&mcp.worked);
    let w = all.entry((ctx.session.clone(), page.clone())).or_default();
    let (lines, rest) = ctx
        .ws()
        .with(&t.project, |p| {
            let (now, edits) = p.user_edits(&page, w.seen.unwrap_or(0));
            let first = w.seen.replace(now).is_none();
            let pg = p.page(&page)?;
            w.frames.extend(named.iter().filter_map(|id| pg.frame_of(id)));
            let mine: Vec<_> = if first { vec![] } else { edits.into_iter().filter(|e| e.frame.as_ref().is_none_or(|f| w.frames.contains(f))).collect() };
            let lines: Vec<String> = mine
                .iter()
                .rev()
                .take(6)
                .map(|e| {
                    let line = if e.frame.is_some() { pg.tree_summary(&e.id, 0, 1).into_iter().next().map(|l| l.line.trim().to_owned()) } else { None };
                    let also = if named.contains(&e.id) { " (you are changing this one too)" } else { "" };
                    format!("- {}{also}", line.unwrap_or_else(|| format!("{} (removed)", e.id)))
                })
                .collect();
            Ok((lines, mine.len().saturating_sub(6)))
        })
        .ok()?;
    if lines.is_empty() {
        return None;
    }
    let more = if rest > 0 { format!("\n- and {rest} more") } else { String::new() };
    Some(format!("The user edited this since your last call:\n{}{more}\nYour call went through. Build on their edits unless your change is better for what they asked; nothing is locked.", lines.join("\n")))
}

/// Starts the server on a random loopback port.
pub fn start(app: &AppHandle) {
    icons::warm();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = serve(app).await {
            tracing::error!(%err, "the MCP server stopped");
        }
    });
}

async fn serve(app: AppHandle) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let mcp = app.state::<Arc<Mcp>>().inner().clone();
    *lock(&mcp.port) = Some(port);
    mcp.publish();
    tracing::info!(port, "MCP server listening");
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts(
            ["127.0.0.1", "localhost"]
                .into_iter()
                .flat_map(|h| [h.to_owned(), format!("{h}:{port}")]),
        )
        .enforce_origin_validation();
    let server = Server { app: app.clone() };
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    let router = axum::Router::new()
        .nest_service("/mcp", service)
        .layer(middleware::from_fn_with_state(mcp, auth))
        // What an agent needs to know about Beryl, readable without a key (it holds nothing private).
        .route("/llms.txt", axum::routing::get(|| async { ([("content-type", "text/plain; charset=utf-8")], LLMS_TXT) }));
    axum::serve(listener, router)
        .await
        .map_err(|e| e.to_string())
}

type McpState<'a> = tauri::State<'a, Arc<Mcp>>;

/// The server's address and size, for Connect AI and the dock.
#[tauri::command]
#[specta::specta]
pub fn mcp_info(mcp: McpState<'_>) -> McpInfo {
    McpInfo {
        url: mcp.url(),
        tools: tools::all().len() as u32,
    }
}

/// The token for a client the user connects (Claude Code, Codex, Cursor…), kept between launches.
#[tauri::command]
#[specta::specta]
pub fn mcp_client_token(mcp: McpState<'_>, client: String) -> Result<String, String> {
    let client = client.trim();
    if client.is_empty() || client == IN_APP {
        return Err("choose a client name".into());
    }
    mcp.token_for(client)
}

/// The main window reports where the user is looking, so agents default to it.
#[tauri::command]
#[specta::specta]
pub fn mcp_focus(mcp: McpState<'_>, focus: Focus) {
    *lock(&mcp.focus) = focus;
}

/// The frame base styles and the library fonts, so Rust can build documents to render.
#[tauri::command]
#[specta::specta]
pub fn render_set_assets(mcp: McpState<'_>, base_css: String, fonts: Vec<FontRef>) {
    *lock(&mcp.assets) = RenderAssets { base_css, fonts };
}

/// The user's answer to an `mcp-ask` question.
#[tauri::command]
#[specta::specta]
pub fn mcp_answer(mcp: McpState<'_>, id: u32, allow: bool) {
    if let Some(tx) = lock(&mcp.asks).remove(&id) {
        let _ = tx.send(allow);
    }
}

#[cfg(test)]
mod delivery_tests {
    use super::{Delivery, delivery};

    /// A question never brings Beryl forward: no window asks nobody, an open one flashes its
    /// taskbar button only when the user is elsewhere (D-232).
    #[test]
    fn questions_never_pull_beryl_forward() {
        assert_eq!(delivery(false, false, false), Delivery::Unseen);
        assert_eq!(delivery(false, true, false), Delivery::Unseen);
        assert_eq!(delivery(true, true, false), Delivery::Shown { flash: false });
        assert_eq!(delivery(true, false, false), Delivery::Shown { flash: true });
        assert_eq!(delivery(true, true, true), Delivery::Shown { flash: true });
    }
}

#[cfg(test)]
mod access_tests {
    use super::Mcp;

    /// A dock chat's Full access follows each turn's mode and ends with its session (D-232).
    #[test]
    fn dock_full_access_follows_the_turn_and_ends_with_it() {
        let dir = std::env::temp_dir().join(format!("beryl-access-{}", std::process::id()));
        let mcp = Mcp::new(dir.clone());
        let turn = "claude-a1b2c3";
        let _token = mcp.session_token(turn);
        assert!(!mcp.dock_full_access(turn), "a new turn is not full access");
        mcp.set_full_access(turn, true);
        assert!(mcp.dock_full_access(turn));
        assert!(!mcp.dock_full_access("codex-a1b2c3"), "only that turn");
        mcp.set_full_access(turn, false);
        assert!(!mcp.dock_full_access(turn), "the chat moved off Full access");
        mcp.set_full_access(turn, true);
        mcp.end_session(turn);
        assert!(!mcp.dock_full_access(turn), "gone with the session");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod conversation_tests {
    use super::{Mcp, Target, conversation_id};

    /// What a conversation did survives a Beryl restart (D-233): pick_skills, the skills read,
    /// the brief and its project. Other sessions are not saved.
    #[test]
    fn a_conversation_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("beryl-conv-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let conv = "conv-00ff00ff00ff00ff";
        {
            let mcp = Mcp::new(dir.clone());
            mcp.note_picked(conv);
            mcp.note_read(conv, "impeccable/polish");
            assert!(mcp.note_briefed(conv));
            mcp.set_target(conv, Target { project: "p1".into(), page: Some("pg1".into()), path: Some("C:/x".into()) });
            mcp.note_picked("mcp-session-123");
        }
        let mcp = Mcp::new(dir.clone());
        assert!(mcp.has_picked(conv));
        assert!(mcp.missing_core(conv, &["impeccable".into()]).is_empty());
        assert!(!mcp.note_briefed(conv), "already briefed before the restart");
        assert_eq!(mcp.target(conv).and_then(|t| t.path), Some("C:/x".into()));
        assert!(!mcp.has_picked("mcp-session-123"), "plain sessions are not saved");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A copy that closed left its address behind; the running one puts its own back.
    #[test]
    fn the_running_copy_can_publish_its_address_again() {
        let dir = tempfile::tempdir().unwrap();
        let mcp = Mcp::new(dir.path().to_path_buf());
        let file = super::shim::discovery_file(dir.path());
        std::fs::write(&file, r#"{"url":"http://127.0.0.1:1/mcp","bridge":"old"}"#).unwrap();
        mcp.publish();
        assert!(std::fs::read_to_string(&file).unwrap().contains(":1/mcp"), "no server yet: nothing to say");
        *super::lock(&mcp.port) = Some(4321);
        mcp.publish();
        let now = std::fs::read_to_string(&file).unwrap();
        assert!(now.contains("127.0.0.1:4321/mcp") && now.contains(&mcp.bridge), "{now}");
    }

    #[test]
    fn conversation_ids_are_checked() {
        assert!(conversation_id("conv-0123abcd").is_some());
        assert!(conversation_id("conv-").is_none());
        assert!(conversation_id("conv-xyz").is_none());
        assert!(conversation_id("session-0123").is_none());
    }
}
