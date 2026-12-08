// SPDX-License-Identifier: AGPL-3.0-only
//! Wire framing, peer roles, awareness state and invite links (BUILD §9, D-060).
//!
//! Plaintext wire format (before XChaCha20-Poly1305 encryption):
//!   [version: u8 = 1][kind: u8][payload...]
//!   - 0x01 ProjectSync: yrs::sync::SyncMessage v1 bytes for the project doc
//!   - 0x02 PageSync:    [page_id_len: u16 BE][page_id utf8][yrs::sync::SyncMessage v1 bytes]
//!   - 0x03 Awareness:   JSON-encoded `AwarenessState`
//!   - 0x04 Control:     JSON-encoded `ControlMsg`

use serde::{Deserialize, Serialize};
use specta::Type;
use thiserror::Error;

pub const WIRE_VERSION: u8 = 1;
const KIND_PROJECT_SYNC: u8 = 0x01;
const KIND_PAGE_SYNC: u8 = 0x02;
const KIND_AWARENESS: u8 = 0x03;
const KIND_CONTROL: u8 = 0x04;

/// Access level inside a room (BUILD §9: view, comment, edit; host owns disk persistence).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Host,
    Edit,
    Comment,
    View,
}

impl Role {
    pub fn can_edit_nodes(self) -> bool {
        matches!(self, Role::Host | Role::Edit)
    }

    pub fn can_comment(self) -> bool {
        matches!(self, Role::Host | Role::Edit | Role::Comment)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Host => "host",
            Role::Edit => "edit",
            Role::Comment => "comment",
            Role::View => "view",
        }
    }

    pub fn parse_guest(s: &str) -> Option<Role> {
        match s {
            "edit" => Some(Role::Edit),
            "comment" => Some(Role::Comment),
            "view" => Some(Role::View),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Viewport {
    pub pan_x: f64,
    pub pan_y: f64,
    pub zoom: f64,
}

/// Summary of one local agent running on a peer's machine, broadcast in awareness so everyone
/// sees "Claude · <owner>" cursors and statuses (BUILD §9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentAwareness {
    pub client: String,
    pub agent_id: String,
    pub label: String,
    pub owner_name: String,
    pub colour: String,
    pub page: String,
    pub focus: Vec<String>,
    pub status: String,
}

/// Live presence state for one peer (ARCHITECTURE §2.8: cursor, selection, viewport, name,
/// colour, role, and local agents).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AwarenessState {
    pub peer_id: String,
    pub name: String,
    pub colour: String,
    pub role: Role,
    pub page: Option<String>,
    pub cursor: Option<Point>,
    pub selection: Vec<String>,
    pub viewport: Option<Viewport>,
    #[serde(default)]
    pub agents: Vec<AgentAwareness>,
    #[specta(type = f64)]
    pub updated_at: i64,
}

/// Public metadata for a connected peer, shown in the Share dialog and title-bar avatar stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PeerInfo {
    pub peer_id: String,
    pub name: String,
    pub colour: String,
    pub role: Role,
    pub online: bool,
}

/// Room lifecycle & permission control messages (always sent encrypted inside the room cipher).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ControlMsg {
    /// Guest introduces itself after connecting.
    Hello {
        peer_id: String,
        name: String,
        colour: String,
        requested_role: Role,
        /// The invite's grant token (from its `#grant=` fragment); the host assigns the role
        /// this token grants, never more than that (review fix D-155).
        #[serde(default)]
        grant: String,
    },
    /// Host admits the guest with its assigned role, project metadata, and current peer list.
    Welcome {
        room_id: String,
        project_id: String,
        project_name: String,
        assigned_role: Role,
        allow_save_copy: bool,
        epoch: u32,
        peers: Vec<PeerInfo>,
    },
    /// Host updates the active peer list or a peer's role.
    PeerRoster {
        peers: Vec<PeerInfo>,
        allow_save_copy: bool,
    },
    /// Host rotates the room key after revoking a peer (delivered only to remaining peers under
    /// the current epoch key before switching to `new_epoch`).
    KeyRotate {
        new_epoch: u32,
        /// Base64url-encoded 32-byte replacement room key.
        new_key: String,
        revoked_peer_id: String,
    },
    /// Host explicitly revokes a peer before closing its transport.
    Revoked { reason: String },
    /// Peer notifies others it is leaving cleanly.
    Bye { peer_id: String },
}

/// Plaintext room wire message (encrypted on the wire by `crypto::RoomCipher`).
#[derive(Debug, Clone, PartialEq)]
pub enum WireMsg {
    /// `yrs::sync::SyncMessage` v1 bytes for the project doc.
    ProjectSync(Vec<u8>),
    /// `yrs::sync::SyncMessage` v1 bytes for one page doc.
    PageSync { page_id: String, payload: Vec<u8> },
    /// Ephemeral peer awareness state.
    Awareness(AwarenessState),
    /// Room control message.
    Control(ControlMsg),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WireError {
    #[error("frame too short")]
    TooShort,
    #[error("unsupported wire version {0}")]
    UnsupportedVersion(u8),
    #[error("unknown frame kind {0}")]
    UnknownKind(u8),
    #[error("invalid utf-8 in page id")]
    InvalidUtf8,
    #[error("invalid json payload: {0}")]
    Json(String),
}

impl WireMsg {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut buf = Vec::new();
        buf.push(WIRE_VERSION);
        match self {
            WireMsg::ProjectSync(data) => {
                buf.push(KIND_PROJECT_SYNC);
                buf.extend_from_slice(data);
            }
            WireMsg::PageSync { page_id, payload } => {
                buf.push(KIND_PAGE_SYNC);
                let id_bytes = page_id.as_bytes();
                let len = u16::try_from(id_bytes.len()).map_err(|_| WireError::TooShort)?;
                buf.extend_from_slice(&len.to_be_bytes());
                buf.extend_from_slice(id_bytes);
                buf.extend_from_slice(payload);
            }
            WireMsg::Awareness(state) => {
                buf.push(KIND_AWARENESS);
                let json = serde_json::to_vec(state).map_err(|e| WireError::Json(e.to_string()))?;
                buf.extend_from_slice(&json);
            }
            WireMsg::Control(ctrl) => {
                buf.push(KIND_CONTROL);
                let json = serde_json::to_vec(ctrl).map_err(|e| WireError::Json(e.to_string()))?;
                buf.extend_from_slice(&json);
            }
        }
        Ok(buf)
    }

    pub fn decode(bytes: &[u8]) -> Result<WireMsg, WireError> {
        if bytes.len() < 2 {
            return Err(WireError::TooShort);
        }
        if bytes[0] != WIRE_VERSION {
            return Err(WireError::UnsupportedVersion(bytes[0]));
        }
        let body = &bytes[2..];
        match bytes[1] {
            KIND_PROJECT_SYNC => Ok(WireMsg::ProjectSync(body.to_vec())),
            KIND_PAGE_SYNC => {
                if body.len() < 2 {
                    return Err(WireError::TooShort);
                }
                let id_len = u16::from_be_bytes([body[0], body[1]]) as usize;
                if body.len() < 2 + id_len {
                    return Err(WireError::TooShort);
                }
                let page_id = std::str::from_utf8(&body[2..2 + id_len])
                    .map_err(|_| WireError::InvalidUtf8)?
                    .to_owned();
                let payload = body[2 + id_len..].to_vec();
                Ok(WireMsg::PageSync { page_id, payload })
            }
            KIND_AWARENESS => {
                let state: AwarenessState =
                    serde_json::from_slice(body).map_err(|e| WireError::Json(e.to_string()))?;
                Ok(WireMsg::Awareness(state))
            }
            KIND_CONTROL => {
                let ctrl: ControlMsg =
                    serde_json::from_slice(body).map_err(|e| WireError::Json(e.to_string()))?;
                Ok(WireMsg::Control(ctrl))
            }
            k => Err(WireError::UnknownKind(k)),
        }
    }
}

/// Parsed invite link (`beryl://room/<roomId>?role=<view|comment|edit>&lan=<host:port>&relay=<wsUrl>#key=<base64url>`).
/// The 256-bit room key lives **only** in the URL fragment (`#key=...`), never in the path or query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InviteLink {
    pub room_id: String,
    pub role: Role,
    pub lan_addr: Option<String>,
    pub relay_url: Option<String>,
    pub allow_save_copy: bool,
    /// Base64url-encoded 32-byte room key (from the `#key=` fragment).
    pub room_key: String,
    /// Key epoch the room key belongs to (`#ep=`; rises by one on every revocation).
    #[serde(default)]
    pub epoch: u32,
    /// Host-minted role grant (`#grant=`). The `role` query parameter is only a hint for the UI;
    /// this token is what the host checks.
    #[serde(default)]
    pub grant: String,
}

impl InviteLink {
    pub fn to_url(&self) -> String {
        let mut params = vec![format!("role={}", self.role.as_str())];
        if let Some(lan) = &self.lan_addr {
            params.push(format!("lan={}", pct_encode(lan)));
        }
        if let Some(relay) = &self.relay_url {
            params.push(format!("relay={}", pct_encode(relay)));
        }
        if self.allow_save_copy {
            params.push("copy=1".into());
        }
        let mut frag = format!("key={}", self.room_key);
        if self.epoch != 0 {
            frag.push_str(&format!("&ep={}", self.epoch));
        }
        if !self.grant.is_empty() {
            frag.push_str(&format!("&grant={}", self.grant));
        }
        format!("beryl://room/{}?{}#{frag}", self.room_id, params.join("&"))
    }

    pub fn parse(input: &str) -> Result<InviteLink, String> {
        let trimmed = input.trim();
        let rest = trimmed
            .strip_prefix("beryl://room/")
            .ok_or_else(|| "invite link must start with beryl://room/".to_owned())?;
        let (before_frag, frag) = rest
            .split_once('#')
            .ok_or_else(|| "invite link is missing #key= fragment".to_owned())?;
        let room_key = frag
            .split('&')
            .find_map(|kv| kv.strip_prefix("key="))
            .filter(|k| !k.is_empty())
            .ok_or_else(|| "invite link fragment is missing key=".to_owned())?
            .to_owned();
        let frag_value = |name: &str| {
            frag.split('&')
                .find_map(|kv| kv.strip_prefix(name).and_then(|v| v.strip_prefix('=')))
                .map(str::to_owned)
        };
        let epoch = match frag_value("ep") {
            Some(v) => v.parse::<u32>().map_err(|_| format!("invalid key epoch {v}"))?,
            None => 0,
        };
        let grant = frag_value("grant").unwrap_or_default();
        let (room_id, query) = match before_frag.split_once('?') {
            Some((r, q)) => (r, q),
            None => (before_frag, ""),
        };
        if room_id.is_empty()
            || !room_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("invalid room id in invite link".into());
        }
        let mut role = Role::View;
        let mut lan_addr = None;
        let mut relay_url = None;
        let mut allow_save_copy = false;
        for part in query.split('&').filter(|s| !s.is_empty()) {
            if let Some((k, v)) = part.split_once('=') {
                let v = pct_decode(v);
                match k {
                    "role" => {
                        role = Role::parse_guest(&v)
                            .ok_or_else(|| format!("unknown invite role {v}"))?;
                    }
                    "lan" if !v.is_empty() => lan_addr = Some(v),
                    "relay" if !v.is_empty() => relay_url = Some(v),
                    "copy" => allow_save_copy = v == "1" || v == "true",
                    _ => {}
                }
            }
        }
        Ok(InviteLink {
            room_id: room_id.to_owned(),
            role,
            lan_addr,
            relay_url,
            allow_save_copy,
            room_key,
            epoch,
            grant,
        })
    }
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b':') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
