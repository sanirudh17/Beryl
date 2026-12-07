// SPDX-License-Identifier: AGPL-3.0-only
//! Transport-agnostic y-sync engine (BUILD §9, ARCHITECTURE §2.8, D-060).
//!
//! Speaks `yrs::sync::SyncMessage` (SyncStep1, SyncStep2, Update) for the project doc and every
//! page doc, tracks peer awareness, and enforces host-side view/comment/edit permissions.

use std::collections::HashMap;

use beryl_core::project::{PROJECT_PAGE, Project, ProjectError};
use thiserror::Error;
use yrs::sync::SyncMessage;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;

use crate::protocol::{AwarenessState, ControlMsg, PeerInfo, Role, WireMsg};

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("project error: {0}")]
    Project(#[from] ProjectError),
    #[error("y-sync decode error: {0}")]
    SyncDecode(String),
}

/// Why the host dropped an incoming update without applying it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropReason {
    UnknownPeer,
    ViewOnlyCannotWrite,
    CommentOnlyCannotEditNodes,
    CommentOnlyCannotModifyProjectMap,
}

/// One outbound message the transport should encrypt and send to `to` (or broadcast if `None`).
#[derive(Debug, Clone, PartialEq)]
pub struct Outbound {
    /// Target peer id, or `None` to send to all connected peers except `skip`.
    pub to: Option<String>,
    /// Peer id to exclude when broadcasting (`to == None`).
    pub skip: Option<String>,
    pub msg: WireMsg,
}

/// Result of handling one incoming `WireMsg` from `from_peer`.
#[derive(Debug, Default)]
pub struct Handled {
    pub outbound: Vec<Outbound>,
    pub dropped: Option<DropReason>,
    /// Root maps changed on the project doc (`pages`, `tasks`, `claims`, `comments`, …).
    pub project_maps_changed: Vec<String>,
    /// Page id modified, if any.
    pub page_changed: Option<String>,
    /// Updated awareness snapshot if this message carried awareness.
    pub awareness_updated: Option<AwarenessState>,
    /// Control event surfaced to the room manager (e.g. KeyRotate, Revoked, Welcome).
    pub control: Option<ControlMsg>,
}

/// Transport-agnostic multiplayer sync state machine for one open project.
pub struct SyncEngine {
    local_peer: String,
    local_role: Role,
    allow_save_copy: bool,
    peers: HashMap<String, PeerInfo>,
    awareness: HashMap<String, AwarenessState>,
}

impl SyncEngine {
    pub fn new(local_peer: impl Into<String>, local_role: Role) -> Self {
        Self {
            local_peer: local_peer.into(),
            local_role,
            allow_save_copy: false,
            peers: HashMap::new(),
            awareness: HashMap::new(),
        }
    }

    pub fn local_peer(&self) -> &str {
        &self.local_peer
    }

    pub fn local_role(&self) -> Role {
        self.local_role
    }

    pub fn is_host(&self) -> bool {
        self.local_role == Role::Host
    }

    pub fn set_local_role(&mut self, role: Role) {
        self.local_role = role;
    }

    pub fn allow_save_copy(&self) -> bool {
        self.allow_save_copy
    }

    pub fn set_allow_save_copy(&mut self, allow: bool) {
        self.allow_save_copy = allow;
    }

    pub fn add_peer(&mut self, peer: PeerInfo) {
        self.peers.insert(peer.peer_id.clone(), peer);
    }

    pub fn remove_peer(&mut self, peer_id: &str) -> Option<PeerInfo> {
        self.awareness.remove(peer_id);
        self.peers.remove(peer_id)
    }

    pub fn set_peer_role(&mut self, peer_id: &str, role: Role) -> bool {
        if let Some(p) = self.peers.get_mut(peer_id) {
            p.role = role;
            true
        } else {
            false
        }
    }

    pub fn peer_role(&self, peer_id: &str) -> Option<Role> {
        self.peers.get(peer_id).map(|p| p.role)
    }

    pub fn peers(&self) -> Vec<PeerInfo> {
        let mut v: Vec<PeerInfo> = self.peers.values().cloned().collect();
        v.sort_by(|a, b| a.peer_id.cmp(&b.peer_id));
        v
    }

    pub fn awareness_list(&self) -> Vec<AwarenessState> {
        let mut v: Vec<AwarenessState> = self.awareness.values().cloned().collect();
        v.sort_by(|a, b| a.peer_id.cmp(&b.peer_id));
        v
    }

    /// Produces initial `SyncStep1` messages for the project doc and every known page doc,
    /// to initiate a full y-sync handshake with `target_peer`.
    pub fn handshake_start(
        &self,
        project: &mut Project,
        target_peer: &str,
    ) -> Result<Vec<Outbound>, EngineError> {
        let mut out = Vec::new();
        let proj_sv = project.project_state_vector();
        out.push(Outbound {
            to: Some(target_peer.to_owned()),
            skip: None,
            msg: WireMsg::ProjectSync(SyncMessage::SyncStep1(proj_sv).encode_v1()),
        });
        for info in project.pages() {
            let sv = project.page_state_vector(&info.id)?;
            out.push(Outbound {
                to: Some(target_peer.to_owned()),
                skip: None,
                msg: WireMsg::PageSync {
                    page_id: info.id,
                    payload: SyncMessage::SyncStep1(sv).encode_v1(),
                },
            });
        }
        Ok(out)
    }

    /// Packages a local `Project` update `(doc_id, origin, update_bytes)` into an outbound
    /// broadcast message, skipping updates that originated from a remote peer (no echo) and
    /// enforcing the local peer's role before sending.
    pub fn on_local_update(&self, doc_id: &str, origin: &str, update: &[u8]) -> Option<Outbound> {
        if origin.starts_with("remote:") {
            return None;
        }
        // Guests also refuse locally (ARCHITECTURE §2.8).
        if doc_id == PROJECT_PAGE {
            if !self.local_role.can_comment() {
                return None;
            }
            return Some(Outbound {
                to: None,
                skip: None,
                msg: WireMsg::ProjectSync(SyncMessage::Update(update.to_vec()).encode_v1()),
            });
        }
        if !self.local_role.can_edit_nodes() {
            return None;
        }
        Some(Outbound {
            to: None,
            skip: None,
            msg: WireMsg::PageSync {
                page_id: doc_id.to_owned(),
                payload: SyncMessage::Update(update.to_vec()).encode_v1(),
            },
        })
    }

    /// Handles one decrypted incoming `WireMsg` from `from_peer`.
    pub fn handle(
        &mut self,
        project: &mut Project,
        from_peer: &str,
        msg: WireMsg,
    ) -> Result<Handled, EngineError> {
        let mut h = Handled::default();
        match msg {
            WireMsg::ProjectSync(bytes) => {
                let sm = SyncMessage::decode_v1(&bytes)
                    .map_err(|e| EngineError::SyncDecode(e.to_string()))?;
                self.handle_project_sync(project, from_peer, sm, &mut h)?;
            }
            WireMsg::PageSync { page_id, payload } => {
                let sm = SyncMessage::decode_v1(&payload)
                    .map_err(|e| EngineError::SyncDecode(e.to_string()))?;
                self.handle_page_sync(project, from_peer, &page_id, sm, &mut h)?;
            }
            WireMsg::Awareness(mut state) => {
                // On the host, pin sender identity to the authenticated packet sender so a guest
                // cannot spoof another peer; on guests, the host relays other peers' awareness so
                // keep the host-verified `state.peer_id`.
                if self.is_host() || state.peer_id.is_empty() {
                    state.peer_id = from_peer.to_owned();
                }
                if let Some(p) = self.peers.get(&state.peer_id) {
                    state.role = p.role;
                }
                self.awareness.insert(state.peer_id.clone(), state.clone());
                if self.is_host() {
                    h.outbound.push(Outbound {
                        to: None,
                        skip: Some(from_peer.to_owned()),
                        msg: WireMsg::Awareness(state.clone()),
                    });
                }
                h.awareness_updated = Some(state);
            }
            WireMsg::Control(ctrl) => {
                match &ctrl {
                    ControlMsg::PeerRoster {
                        peers,
                        allow_save_copy,
                    } => {
                        if !self.is_host() {
                            self.allow_save_copy = *allow_save_copy;
                            self.peers.clear();
                            for p in peers {
                                if p.peer_id == self.local_peer {
                                    self.local_role = p.role;
                                } else {
                                    self.peers.insert(p.peer_id.clone(), p.clone());
                                }
                            }
                        }
                    }
                    ControlMsg::Welcome {
                        assigned_role,
                        allow_save_copy,
                        peers,
                        ..
                    } => {
                        if !self.is_host() {
                            self.local_role = *assigned_role;
                            self.allow_save_copy = *allow_save_copy;
                            self.peers.clear();
                            for p in peers {
                                if p.peer_id != self.local_peer {
                                    self.peers.insert(p.peer_id.clone(), p.clone());
                                }
                            }
                        }
                    }
                    ControlMsg::Bye { peer_id } => {
                        self.remove_peer(peer_id);
                    }
                    _ => {}
                }
                h.control = Some(ctrl);
            }
        }
        Ok(h)
    }

    fn handle_project_sync(
        &mut self,
        project: &mut Project,
        from_peer: &str,
        sm: SyncMessage,
        h: &mut Handled,
    ) -> Result<(), EngineError> {
        match sm {
            SyncMessage::SyncStep1(remote_sv) => {
                let diff = project.project_diff(&remote_sv);
                h.outbound.push(Outbound {
                    to: Some(from_peer.to_owned()),
                    skip: None,
                    msg: WireMsg::ProjectSync(SyncMessage::SyncStep2(diff).encode_v1()),
                });
            }
            SyncMessage::SyncStep2(update) | SyncMessage::Update(update) => {
                if update.is_empty() {
                    return Ok(());
                }
                if self.is_host() {
                    let Some(role) = self.peer_role(from_peer) else {
                        h.dropped = Some(DropReason::UnknownPeer);
                        return Ok(());
                    };
                    if !role.can_comment() {
                        h.dropped = Some(DropReason::ViewOnlyCannotWrite);
                        return Ok(());
                    }
                    if role == Role::Comment
                        && !project.is_comment_only_project_update(&update)?
                    {
                        h.dropped = Some(DropReason::CommentOnlyCannotModifyProjectMap);
                        return Ok(());
                    }
                }
                let prev_pages: Vec<String> =
                    project.pages().into_iter().map(|p| p.id).collect();
                let changed = project.apply_remote_project(&update, from_peer)?;
                h.project_maps_changed = changed;
                // If new pages arrived from the remote project doc, request their page docs!
                for p in project.pages() {
                    if !prev_pages.contains(&p.id) {
                        let sv = project.page_state_vector(&p.id)?;
                        h.outbound.push(Outbound {
                            to: Some(from_peer.to_owned()),
                            skip: None,
                            msg: WireMsg::PageSync {
                                page_id: p.id,
                                payload: SyncMessage::SyncStep1(sv).encode_v1(),
                            },
                        });
                    }
                }
                if self.is_host() {
                    h.outbound.push(Outbound {
                        to: None,
                        skip: Some(from_peer.to_owned()),
                        msg: WireMsg::ProjectSync(SyncMessage::Update(update).encode_v1()),
                    });
                }
            }
        }
        Ok(())
    }

    fn handle_page_sync(
        &mut self,
        project: &mut Project,
        from_peer: &str,
        page_id: &str,
        sm: SyncMessage,
        h: &mut Handled,
    ) -> Result<(), EngineError> {
        match sm {
            SyncMessage::SyncStep1(remote_sv) => {
                if let Ok(diff) = project.page_diff(page_id, &remote_sv) {
                    h.outbound.push(Outbound {
                        to: Some(from_peer.to_owned()),
                        skip: None,
                        msg: WireMsg::PageSync {
                            page_id: page_id.to_owned(),
                            payload: SyncMessage::SyncStep2(diff).encode_v1(),
                        },
                    });
                }
            }
            SyncMessage::SyncStep2(update) | SyncMessage::Update(update) => {
                if update.is_empty() {
                    return Ok(());
                }
                if self.is_host() {
                    let Some(role) = self.peer_role(from_peer) else {
                        h.dropped = Some(DropReason::UnknownPeer);
                        return Ok(());
                    };
                    if !role.can_edit_nodes() {
                        h.dropped = Some(if role == Role::View {
                            DropReason::ViewOnlyCannotWrite
                        } else {
                            DropReason::CommentOnlyCannotEditNodes
                        });
                        return Ok(());
                    }
                }
                // Apply remote update + deterministic cycle/orphan repair (D-074).
                project.apply_remote(page_id, &update, from_peer)?;
                h.page_changed = Some(page_id.to_owned());
                if self.is_host() {
                    // Relay the latest diff (including any cycle/orphan repair) to other peers.
                    h.outbound.push(Outbound {
                        to: None,
                        skip: Some(from_peer.to_owned()),
                        msg: WireMsg::PageSync {
                            page_id: page_id.to_owned(),
                            payload: SyncMessage::Update(update).encode_v1(),
                        },
                    });
                }
            }
        }
        Ok(())
    }
}
