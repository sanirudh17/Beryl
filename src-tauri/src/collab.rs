// SPDX-License-Identifier: AGPL-3.0-only
//! Tauri integration for Beryl multiplayer rooms (BUILD §9, D-060, D-152, D-153).
//!
//! Manages one active `RoomHost` or `RoomGuest` per open project, bridges `beryl_sync` events
//! into the main webview (`collab-event`, `board-changed`, `app-command`), enforces local guest
//! permissions before writes, and exposes typed `tauri-specta` commands for the Share UI,
//! presence avatars, follow mode, and LAN discovery.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use beryl_core::project::{Project, ProjectInfo};
use beryl_sync::{
    AwarenessState, GuestConfig, HostConfig, InviteLink, LanRoomAdvert, PeerInfo, ProjectStore,
    Role, RoomEvent, RoomGuest, RoomHost, discover_lan_rooms,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

use crate::documents::Workspace;

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;
pub(crate) type Cm<'a> = tauri::State<'a, Arc<CollabManager>>;

/// Palette of distinct collaborator colours (outside Cobalt selection blue).
const PEER_COLOURS: &[&str] = &[
    "#0ca678", "#e8590c", "#ae3ec9", "#d6336c", "#1098ad", "#e67700", "#237a36", "#5c7cfa",
];

/// Adapter letting `beryl-sync` operate directly on an open project inside `Workspace`.
pub struct WorkspaceProject {
    ws: Arc<Workspace>,
    project_id: String,
}

impl ProjectStore for WorkspaceProject {
    fn with_project<R>(
        &self,
        f: impl FnOnce(&mut Project) -> Result<R, String>,
    ) -> Result<R, String> {
        self.ws.with_raw(&self.project_id, f)
    }
}

enum ActiveRoom {
    Host(RoomHost<WorkspaceProject>),
    Guest {
        room: RoomGuest<WorkspaceProject>,
        room_id: String,
        lan_addr: Option<String>,
        relay_url: Option<String>,
    },
}

/// Snapshot of a project's live room, sent to the Share UI and TitleBar avatars.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RoomSnapshot {
    pub room_id: String,
    pub project_id: String,
    pub is_host: bool,
    pub local_peer_id: String,
    pub local_name: String,
    pub local_colour: String,
    pub local_role: Role,
    pub allow_save_copy: bool,
    pub epoch: u32,
    pub lan_addr: Option<String>,
    pub relay_url: Option<String>,
    pub invite_url: Option<String>,
    pub peers: Vec<PeerInfo>,
    pub awareness: Vec<AwarenessState>,
}

/// Result of joining a room as a guest: the local guest project + room snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JoinedRoom {
    pub project: ProjectInfo,
    pub room: RoomSnapshot,
}

/// Event pushed to the main webview (`collab-event`) whenever room membership, awareness,
/// key epoch, or revocation changes.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum CollabEvent {
    Snapshot {
        project_id: String,
        room: RoomSnapshot,
    },
    Awareness {
        project_id: String,
        state: AwarenessState,
    },
    PeerLeft {
        project_id: String,
        peer_id: String,
    },
    Revoked {
        project_id: String,
        reason: String,
    },
    Disconnected {
        project_id: String,
        reason: String,
    },
}

/// A project made by joining a room: a temporary folder that is deleted when it closes, and that
/// can be saved as a copy only while the host allows it (the last answer is remembered after the
/// room ends, so a disconnect or revocation does not unlock it; D-155).
struct GuestProject {
    dir: PathBuf,
    allow_save_copy: bool,
}

pub struct CollabManager {
    local_peer_id: String,
    local_colour: String,
    local_name: Mutex<String>,
    rooms: Mutex<HashMap<String, ActiveRoom>>,
    rooms_dir: PathBuf,
    guests: Mutex<HashMap<String, GuestProject>>,
}

impl CollabManager {
    /// `rooms_dir` holds joined rooms' temporary projects; leftovers from an earlier run (a crash,
    /// say) are removed here, since nothing can have them open yet.
    pub fn new(rooms_dir: PathBuf) -> Self {
        let _ = std::fs::remove_dir_all(&rooms_dir);
        let peer_id = format!("p-{}", beryl_core::id::token(8));
        let idx = peer_id.bytes().fold(0usize, |a, b| a.wrapping_add(b as usize)) % PEER_COLOURS.len();
        let default_name = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_else(|_| "You".into());
        Self {
            local_peer_id: peer_id,
            local_colour: PEER_COLOURS[idx].to_owned(),
            local_name: Mutex::new(default_name),
            rooms: Mutex::new(HashMap::new()),
            rooms_dir,
            guests: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn rooms_dir(&self) -> &Path {
        &self.rooms_dir
    }

    /// Forgets a joined room's project and hands back its folder for deletion once it is closed.
    pub fn take_guest_dir(&self, project: &str) -> Option<PathBuf> {
        self.guests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(project)
            .map(|g| g.dir)
    }

    fn guest_allows_copy(&self, project: &str) -> Option<bool> {
        self.guests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(project)
            .map(|g| g.allow_save_copy)
    }

    /// Checks whether the local user is allowed to edit canvas nodes in `project`.
    /// Solo projects (not in a room) and Host/Edit rooms are always allowed; View and Comment
    /// guests are refused locally (ARCHITECTURE §2.8; host also enforces on the wire).
    pub fn ensure_can_edit_nodes(&self, project: &str) -> Result<(), String> {
        let rooms = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ActiveRoom::Guest { room, .. }) = rooms.get(project)
            && !room.role().can_edit_nodes()
        {
            return Err(format!(
                "You have {} access in this room, so you cannot change the canvas or the board.",
                room.role().as_str()
            ));
        }
        Ok(())
    }

    pub fn local_name(&self) -> String {
        self.local_name.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn snapshot(&self, project_id: &str) -> Option<RoomSnapshot> {
        let rooms = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let name = self.local_name();
        match rooms.get(project_id)? {
            ActiveRoom::Host(h) => {
                let inv = h.invite_link(h.default_role());
                Some(RoomSnapshot {
                    room_id: h.room_id(),
                    project_id: project_id.to_owned(),
                    is_host: true,
                    local_peer_id: self.local_peer_id.clone(),
                    local_name: name,
                    local_colour: self.local_colour.clone(),
                    local_role: Role::Host,
                    allow_save_copy: inv.allow_save_copy,
                    epoch: h.epoch(),
                    lan_addr: inv.lan_addr.clone(),
                    relay_url: inv.relay_url.clone(),
                    invite_url: Some(inv.to_url()),
                    peers: h.peers(),
                    awareness: h.awareness(),
                })
            }
            ActiveRoom::Guest {
                room,
                room_id,
                lan_addr,
                relay_url,
            } => Some(RoomSnapshot {
                room_id: room_id.clone(),
                project_id: project_id.to_owned(),
                is_host: false,
                local_peer_id: room.peer_id(),
                local_name: name,
                local_colour: self.local_colour.clone(),
                local_role: room.role(),
                allow_save_copy: room.allow_save_copy(),
                epoch: room.epoch(),
                lan_addr: lan_addr.clone(),
                relay_url: relay_url.clone(),
                invite_url: None,
                peers: room.peers(),
                awareness: room.awareness(),
            }),
        }
    }

    pub fn leave(&self, project_id: &str) {
        self.rooms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(project_id);
    }

    fn spawn_event_pump(
        self: &Arc<Self>,
        app: AppHandle,
        project_id: String,
        mut rx: mpsc::UnboundedReceiver<RoomEvent>,
    ) {
        let mgr = self.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(ev) = rx.recv().await {
                match ev {
                    RoomEvent::PeersChanged { allow_save_copy, .. } => {
                        if let Some(g) = mgr
                            .guests
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .get_mut(&project_id)
                        {
                            g.allow_save_copy = allow_save_copy;
                        }
                        if let Some(snap) = mgr.snapshot(&project_id) {
                            let _ = app.emit_to(
                                "main",
                                "collab-event",
                                CollabEvent::Snapshot {
                                    project_id: project_id.clone(),
                                    room: snap,
                                },
                            );
                        }
                    }
                    RoomEvent::RoleChanged(_) | RoomEvent::KeyRotated { .. } => {
                        if let Some(snap) = mgr.snapshot(&project_id) {
                            let _ = app.emit_to(
                                "main",
                                "collab-event",
                                CollabEvent::Snapshot {
                                    project_id: project_id.clone(),
                                    room: snap,
                                },
                            );
                        }
                    }
                    RoomEvent::AwarenessUpdated(state) => {
                        let _ = app.emit_to(
                            "main",
                            "collab-event",
                            CollabEvent::Awareness {
                                project_id: project_id.clone(),
                                state,
                            },
                        );
                    }
                    RoomEvent::PeerLeft(peer_id) => {
                        let _ = app.emit_to(
                            "main",
                            "collab-event",
                            CollabEvent::PeerLeft {
                                project_id: project_id.clone(),
                                peer_id,
                            },
                        );
                    }
                    RoomEvent::ProjectSynced { maps } => {
                        if maps.iter().any(|m| m == "tasks" || m == "claims") {
                            crate::board::changed(&app, &project_id);
                        }
                        for m in maps.iter().filter(|m| crate::design::MAPS.contains(&m.as_str())) {
                            crate::design::changed(&app, &project_id, m);
                        }
                        if maps.iter().any(|m| m == "pages") {
                            let _ = app.emit_to(
                                "main",
                                "app-command",
                                serde_json::json!({ "kind": "pages", "project": project_id }),
                            );
                        }
                    }
                    RoomEvent::PageSynced { .. } => {
                        // DocPatch is already broadcast by Project::apply_remote -> after_write!
                    }
                    RoomEvent::Revoked(reason) => {
                        mgr.leave(&project_id);
                        let _ = app.emit_to(
                            "main",
                            "collab-event",
                            CollabEvent::Revoked {
                                project_id: project_id.clone(),
                                reason,
                            },
                        );
                        break;
                    }
                    RoomEvent::Disconnected(reason) => {
                        mgr.leave(&project_id);
                        let _ = app.emit_to(
                            "main",
                            "collab-event",
                            CollabEvent::Disconnected {
                                project_id: project_id.clone(),
                                reason,
                            },
                        );
                        break;
                    }
                }
            }
        });
    }
}

#[tauri::command]
#[specta::specta]
pub fn room_state(cm: Cm<'_>, project: String) -> Option<RoomSnapshot> {
    cm.snapshot(&project)
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HostRoomRequest {
    pub project: String,
    pub display_name: Option<String>,
    pub default_role: Role,
    pub allow_save_copy: bool,
    pub relay_url: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn room_host_start(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    req: HostRoomRequest,
) -> Result<RoomSnapshot, String> {
    let HostRoomRequest {
        project,
        display_name,
        default_role,
        allow_save_copy,
        relay_url,
    } = req;
    if let Some(n) = display_name.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) {
        *cm.local_name.lock().unwrap_or_else(|e| e.into_inner()) = n;
    }
    let name = cm.local_name();
    let room_id = format!("rm-{}", beryl_core::id::token(8));
    let relay = relay_url.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let store = Arc::new(WorkspaceProject {
        ws: ws.inner().clone(),
        project_id: project.clone(),
    });
    let (host, ev_rx) = RoomHost::start(
        store,
        HostConfig {
            room_id,
            peer_id: cm.local_peer_id.clone(),
            display_name: name,
            colour: cm.local_colour.clone(),
            default_role: if default_role == Role::Host {
                Role::Edit
            } else {
                default_role
            },
            allow_save_copy,
            lan_bind: "0.0.0.0:0".parse().expect("bind addr"),
            advertise_mdns: true,
            relay_url: relay,
            webrtc_loopback: false,
        },
    )
    .await?;

    cm.rooms
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(project.clone(), ActiveRoom::Host(host));
    cm.inner().spawn_event_pump(app, project.clone(), ev_rx);
    cm.snapshot(&project)
        .ok_or_else(|| "room failed to initialize".into())
}

#[tauri::command]
#[specta::specta]
pub fn room_invite_link(cm: Cm<'_>, project: String, role: Role) -> Result<String, String> {
    let rooms = cm.rooms.lock().unwrap_or_else(|e| e.into_inner());
    match rooms.get(&project) {
        Some(ActiveRoom::Host(h)) => Ok(h.invite_link(role).to_url()),
        _ => Err("only the host can generate invite links".into()),
    }
}

#[tauri::command]
#[specta::specta]
pub fn room_set_peer_role(
    cm: Cm<'_>,
    project: String,
    peer_id: String,
    role: Role,
) -> Result<RoomSnapshot, String> {
    {
        let rooms = cm.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ActiveRoom::Host(h)) = rooms.get(&project) else {
            return Err("only the host can change peer permissions".into());
        };
        if !h.set_peer_role(&peer_id, role) {
            return Err(format!("peer {peer_id} not found"));
        }
    }
    cm.snapshot(&project).ok_or_else(|| "room closed".into())
}

#[tauri::command]
#[specta::specta]
pub fn room_set_allow_save_copy(
    cm: Cm<'_>,
    project: String,
    allow: bool,
) -> Result<RoomSnapshot, String> {
    {
        let rooms = cm.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ActiveRoom::Host(h)) = rooms.get(&project) else {
            return Err("only the host can change room settings".into());
        };
        h.set_allow_save_copy(allow);
    }
    cm.snapshot(&project).ok_or_else(|| "room closed".into())
}

#[tauri::command]
#[specta::specta]
pub fn room_revoke_peer(
    cm: Cm<'_>,
    project: String,
    peer_id: String,
) -> Result<RoomSnapshot, String> {
    {
        let rooms = cm.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ActiveRoom::Host(h)) = rooms.get(&project) else {
            return Err("only the host can revoke peers".into());
        };
        h.revoke_peer(&peer_id)?;
    }
    cm.snapshot(&project).ok_or_else(|| "room closed".into())
}

#[tauri::command]
#[specta::specta]
pub async fn room_join(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    invite_url: String,
    display_name: Option<String>,
) -> Result<JoinedRoom, String> {
    let invite = InviteLink::parse(&invite_url)?;
    if let Some(n) = display_name.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) {
        *cm.local_name.lock().unwrap_or_else(|e| e.into_inner()) = n;
    }
    let name = cm.local_name();
    let guest_project_id = format!("room-{}", beryl_core::id::token(8));
    let info = ws.create_guest_project(
        cm.rooms_dir(),
        &format!("Room {}", invite.room_id),
        &guest_project_id,
    )?;
    let guest_dir = PathBuf::from(&info.path);

    let store = Arc::new(WorkspaceProject {
        ws: ws.inner().clone(),
        project_id: info.id.clone(),
    });
    let lan_addr = invite.lan_addr.clone();
    let relay_url = invite.relay_url.clone();
    let room_id = invite.room_id.clone();

    let (guest, ev_rx) = match RoomGuest::join(
        store,
        GuestConfig {
            peer_id: cm.local_peer_id.clone(),
            display_name: name,
            colour: cm.local_colour.clone(),
            invite,
            prefer_relay: false,
            webrtc_loopback: false,
        },
    )
    .await
    {
        Ok(g) => g,
        Err(e) => {
            ws.close_project(&info.id);
            let _ = std::fs::remove_dir_all(&guest_dir);
            return Err(e);
        }
    };
    cm.guests.lock().unwrap_or_else(|e| e.into_inner()).insert(
        info.id.clone(),
        GuestProject {
            dir: guest_dir,
            allow_save_copy: guest.allow_save_copy(),
        },
    );

    cm.rooms.lock().unwrap_or_else(|e| e.into_inner()).insert(
        info.id.clone(),
        ActiveRoom::Guest {
            room: guest,
            room_id,
            lan_addr,
            relay_url,
        },
    );
    cm.inner().spawn_event_pump(app, info.id.clone(), ev_rx);

    // Wait briefly (up to 3 s) for the host's initial project doc to sync at least one page.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        if ws
            .with(&info.id, |p| Ok(!p.pages().is_empty()))
            .unwrap_or(false)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    let room = cm
        .snapshot(&info.id)
        .ok_or_else(|| "room disconnected while joining".to_owned())?;
    Ok(JoinedRoom { project: info, room })
}

#[tauri::command]
#[specta::specta]
pub fn room_leave(cm: Cm<'_>, project: String) {
    cm.leave(&project);
}

#[tauri::command]
#[specta::specta]
pub fn room_save_copy(
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    name: Option<String>,
) -> Result<ProjectInfo, String> {
    let live = {
        let rooms = cm.rooms.lock().unwrap_or_else(|e| e.into_inner());
        match rooms.get(&project) {
            Some(ActiveRoom::Guest { room, .. }) => Some(room.allow_save_copy()),
            _ => None,
        }
    };
    // A joined room's project, live or not, follows the host's last answer.
    if let Some(allowed) = live.or_else(|| cm.guest_allows_copy(&project))
        && !allowed
    {
        return Err("The host has not allowed guests to save a copy of this file.".into());
    }
    ws.save_copy(&project, name)
}

#[tauri::command]
#[specta::specta]
pub async fn room_discover_lan() -> Result<Vec<LanRoomAdvert>, String> {
    tauri::async_runtime::spawn_blocking(|| discover_lan_rooms(Duration::from_millis(900)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
#[specta::specta]
pub fn room_send_awareness(
    cm: Cm<'_>,
    project: String,
    mut state: AwarenessState,
) -> Result<(), String> {
    let rooms = cm.rooms.lock().unwrap_or_else(|e| e.into_inner());
    state.name = cm.local_name();
    state.colour = cm.local_colour.clone();
    match rooms.get(&project) {
        Some(ActiveRoom::Host(h)) => {
            state.peer_id = cm.local_peer_id.clone();
            state.role = Role::Host;
            h.send_awareness(state);
            Ok(())
        }
        Some(ActiveRoom::Guest { room, .. }) => {
            state.peer_id = room.peer_id();
            state.role = room.role();
            room.send_awareness(state);
            Ok(())
        }
        None => Ok(()),
    }
}
