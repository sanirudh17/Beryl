// SPDX-License-Identifier: AGPL-3.0-only
//! Live multiplayer rooms (`RoomHost` and `RoomGuest`), unifying:
//! - direct LAN WebSockets (`tokio-tungstenite`) + mDNS discovery (`mdns.rs`);
//! - internet WebRTC data channels (`str0m`) signalled through `beryl-relay` (`webrtc.rs`);
//! - `SyncEngine` (`yrs::sync`) + `RoomCipher` (`XChaCha20-Poly1305` + key-rotating revocation).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use beryl_core::project::Project;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message as WsMsg;

use crate::crypto::{GrantSecret, RoomCipher, RoomKey};
use crate::engine::{Outbound, SyncEngine};
use crate::mdns::{MdnsAdvertiser, local_lan_ip};
use crate::protocol::{AwarenessState, ControlMsg, InviteLink, PeerInfo, Role, WireMsg};
use crate::webrtc::{DataChannelHandle, connect_via_relay, start_relay_host};

/// How long the host keeps opening previous-epoch packets from peers that stayed in the room
/// after a revocation, so edits already in flight when the key rotated are not lost (D-155).
pub const ROTATION_GRACE: std::time::Duration = std::time::Duration::from_secs(10);

/// Least-privileged of two guest roles (View < Comment < Edit; Host is never granted).
fn least_privileged(a: Role, b: Role) -> Role {
    fn rank(r: Role) -> u8 {
        match r {
            Role::View => 0,
            Role::Comment => 1,
            Role::Edit | Role::Host => 2,
        }
    }
    let r = if rank(a) <= rank(b) { a } else { b };
    if r == Role::Host { Role::Edit } else { r }
}

/// Abstraction over how a room accesses its `beryl_core::Project` (implemented by
/// `Arc<Mutex<Project>>` in tests and by `Workspace` in the Tauri app).
pub trait ProjectStore: Send + Sync + 'static {
    fn with_project<R>(
        &self,
        f: impl FnOnce(&mut Project) -> Result<R, String>,
    ) -> Result<R, String>;
}

impl ProjectStore for Mutex<Project> {
    fn with_project<R>(
        &self,
        f: impl FnOnce(&mut Project) -> Result<R, String>,
    ) -> Result<R, String> {
        let mut p = self.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut p)
    }
}

/// Events emitted by a live room to the UI or test harness.
#[derive(Debug, Clone)]
pub enum RoomEvent {
    PeersChanged {
        peers: Vec<PeerInfo>,
        allow_save_copy: bool,
    },
    AwarenessUpdated(AwarenessState),
    PeerLeft(String),
    ProjectSynced {
        maps: Vec<String>,
    },
    PageSynced {
        page_id: String,
    },
    RoleChanged(Role),
    KeyRotated {
        epoch: u32,
    },
    Revoked(String),
    Disconnected(String),
}

/// Configuration for hosting a room.
#[derive(Debug, Clone)]
pub struct HostConfig {
    pub room_id: String,
    pub peer_id: String,
    pub display_name: String,
    pub colour: String,
    pub default_role: Role,
    pub allow_save_copy: bool,
    /// Bind address for the LAN WebSocket listener (e.g. `0.0.0.0:0` or `127.0.0.1:0`).
    pub lan_bind: SocketAddr,
    /// Whether to advertise on LAN via mDNS.
    pub advertise_mdns: bool,
    /// Optional WebSocket relay URL (e.g. `ws://127.0.0.1:8787/ws` or user-entered server).
    pub relay_url: Option<String>,
    /// Use loopback UDP candidates for WebRTC (for same-machine tests).
    pub webrtc_loopback: bool,
}

struct PeerLink {
    tx: mpsc::UnboundedSender<Vec<u8>>,
    stop: Option<oneshot::Sender<()>>,
}

struct HostShared {
    engine: SyncEngine,
    cipher: RoomCipher,
    room_key: RoomKey,
    grants: GrantSecret,
    room_id: String,
    project_id: String,
    project_name: String,
    host_info: PeerInfo,
    default_role: Role,
    peers: HashMap<String, PeerLink>,
    events: mpsc::UnboundedSender<RoomEvent>,
}

impl HostShared {
    /// Seals `msg` straight onto one connection (used before a peer is registered).
    fn send_on(&mut self, tx: &mpsc::UnboundedSender<Vec<u8>>, msg: &WireMsg) {
        if let Ok(plain) = msg.encode()
            && let Ok(pkt) = self.cipher.seal(&plain)
        {
            let _ = tx.send(pkt);
        }
    }

    fn send_wire(&mut self, peer_id: &str, msg: &WireMsg) {
        let Ok(plain) = msg.encode() else { return };
        let Ok(pkt) = self.cipher.seal(&plain) else {
            return;
        };
        if let Some(link) = self.peers.get(peer_id) {
            let _ = link.tx.send(pkt);
        }
    }

    fn dispatch_outbound(&mut self, items: Vec<Outbound>) {
        for ob in items {
            let Ok(plain) = ob.msg.encode() else { continue };
            match ob.to {
                Some(ref target) => {
                    if let Ok(pkt) = self.cipher.seal(&plain)
                        && let Some(link) = self.peers.get(target)
                    {
                        let _ = link.tx.send(pkt);
                    }
                }
                None => {
                    let targets: Vec<String> = self
                        .peers
                        .keys()
                        .filter(|id| ob.skip.as_deref() != Some(id.as_str()))
                        .cloned()
                        .collect();
                    for t in targets {
                        if let Ok(pkt) = self.cipher.seal(&plain)
                            && let Some(link) = self.peers.get(&t)
                        {
                            let _ = link.tx.send(pkt);
                        }
                    }
                }
            }
        }
    }

    fn roster(&self) -> Vec<PeerInfo> {
        let mut list = vec![self.host_info.clone()];
        list.extend(self.engine.peers());
        list
    }

    fn broadcast_roster(&mut self) {
        let peers = self.roster();
        let allow = self.engine.allow_save_copy();
        let _ = self.events.send(RoomEvent::PeersChanged {
            peers: peers.clone(),
            allow_save_copy: allow,
        });
        let msg = WireMsg::Control(ControlMsg::PeerRoster {
            peers,
            allow_save_copy: allow,
        });
        self.dispatch_outbound(vec![Outbound {
            to: None,
            skip: None,
            msg,
        }]);
    }
}

/// Active multiplayer room hosted by this Beryl instance.
pub struct RoomHost<S: ProjectStore> {
    store: Arc<S>,
    shared: Arc<Mutex<HostShared>>,
    lan_addr: SocketAddr,
    advertised_lan: String,
    relay_url: Option<String>,
    _mdns: Option<MdnsAdvertiser>,
    sink_id: u64,
    stop_lan: Option<oneshot::Sender<()>>,
    stop_relay: Option<oneshot::Sender<()>>,
}

impl<S: ProjectStore> RoomHost<S> {
    pub async fn start(
        store: Arc<S>,
        cfg: HostConfig,
    ) -> Result<(Self, mpsc::UnboundedReceiver<RoomEvent>), String> {
        let room_key = RoomKey::generate().map_err(|e| e.to_string())?;
        let grants = GrantSecret::generate().map_err(|e| e.to_string())?;
        let cipher = RoomCipher::new(&cfg.peer_id, &room_key, 0).map_err(|e| e.to_string())?;
        let mut engine = SyncEngine::new(&cfg.peer_id, Role::Host);
        engine.set_allow_save_copy(cfg.allow_save_copy);

        let (project_id, project_name) = store.with_project(|p| {
            let info = p.info();
            Ok((info.id, info.name))
        })?;

        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let host_info = PeerInfo {
            peer_id: cfg.peer_id.clone(),
            name: cfg.display_name.clone(),
            colour: cfg.colour.clone(),
            role: Role::Host,
            online: true,
        };

        let shared = Arc::new(Mutex::new(HostShared {
            engine,
            cipher,
            room_key,
            grants,
            room_id: cfg.room_id.clone(),
            project_id,
            project_name: project_name.clone(),
            host_info,
            default_role: least_privileged(cfg.default_role, Role::Edit),
            peers: HashMap::new(),
            events: ev_tx,
        }));

        // Register SyncSink on the Project so every local write broadcasts to all peers.
        let (local_tx, mut local_rx) = mpsc::unbounded_channel::<(String, String, Vec<u8>)>();
        let sink_id = store.with_project(|p| {
            let id = p.add_sync_sink(Box::new(move |doc_id, origin, update| {
                local_tx
                    .send((doc_id.to_owned(), origin.to_owned(), update.to_vec()))
                    .is_ok()
            }));
            Ok(id)
        })?;
        {
            let sh = shared.clone();
            tokio::spawn(async move {
                while let Some((doc_id, origin, update)) = local_rx.recv().await {
                    let mut st = sh.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(ob) = st.engine.on_local_update(&doc_id, &origin, &update) {
                        st.dispatch_outbound(vec![ob]);
                    }
                }
            });
        }

        // Bind LAN WebSocket server.
        let listener = TcpListener::bind(cfg.lan_bind)
            .await
            .map_err(|e| format!("bind lan listener: {e}"))?;
        let lan_addr = listener.local_addr().map_err(|e| e.to_string())?;
        let advertised_ip = if lan_addr.ip().is_unspecified() {
            local_lan_ip().unwrap_or_else(|| "127.0.0.1".parse().expect("loopback"))
        } else {
            lan_addr.ip()
        };
        let advertised_lan = format!("{advertised_ip}:{}", lan_addr.port());

        let mdns = if cfg.advertise_mdns {
            MdnsAdvertiser::start(&cfg.room_id, &project_name, &cfg.display_name, lan_addr.port())
                .ok()
        } else {
            None
        };

        let (stop_lan_tx, mut stop_lan_rx) = oneshot::channel::<()>();
        {
            let sh = shared.clone();
            let st_store = store.clone();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = &mut stop_lan_rx => break,
                        res = listener.accept() => {
                            let Ok((stream, _addr)) = res else { break };
                            let sh2 = sh.clone();
                            let store2 = st_store.clone();
                            tokio::spawn(async move {
                                let Ok(ws) = tokio_tungstenite::accept_async(stream).await else { return };
                                let (tx, rx, stop) = bridge_ws(ws);
                                run_host_peer_loop(store2, sh2, None, tx, rx, Some(stop)).await;
                            });
                        }
                    }
                }
            });
        }

        // Optional WebRTC (str0m) listener via beryl-relay.
        let stop_relay = if let Some(ref relay) = cfg.relay_url {
            let (in_tx, mut in_rx) = mpsc::unbounded_channel::<(String, DataChannelHandle)>();
            let stop = start_relay_host(
                relay.clone(),
                cfg.room_id.clone(),
                cfg.peer_id.clone(),
                cfg.webrtc_loopback,
                in_tx,
            )
            .await?;
            let sh = shared.clone();
            let st_store = store.clone();
            tokio::spawn(async move {
                while let Some((remote_id, ch)) = in_rx.recv().await {
                    let sh2 = sh.clone();
                    let store2 = st_store.clone();
                    tokio::spawn(async move {
                        run_host_peer_loop(
                            store2,
                            sh2,
                            Some(remote_id),
                            ch.tx,
                            ch.rx,
                            Some(ch.stop),
                        )
                        .await;
                    });
                }
            });
            Some(stop)
        } else {
            None
        };

        Ok((
            Self {
                store,
                shared,
                lan_addr,
                advertised_lan,
                relay_url: cfg.relay_url,
                _mdns: mdns,
                sink_id,
                stop_lan: Some(stop_lan_tx),
                stop_relay,
            },
            ev_rx,
        ))
    }

    pub fn lan_addr(&self) -> SocketAddr {
        self.lan_addr
    }

    pub fn room_id(&self) -> String {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).room_id.clone()
    }

    pub fn epoch(&self) -> u32 {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).cipher.epoch()
    }

    /// Generates an invite link whose fragment carries the current room key, its epoch, and a
    /// host-minted grant for `role` (the only thing that decides the role a guest gets).
    pub fn invite_link(&self, role: Role) -> InviteLink {
        let st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let role = least_privileged(role, Role::Edit);
        InviteLink {
            room_id: st.room_id.clone(),
            role,
            lan_addr: Some(self.advertised_lan.clone()),
            relay_url: self.relay_url.clone(),
            allow_save_copy: st.engine.allow_save_copy(),
            room_key: st.room_key.to_base64url(),
            epoch: st.cipher.epoch(),
            grant: st.grants.token(&st.room_id, role.as_str()),
        }
    }

    /// The access the host picked for new invites (Share → Default access).
    pub fn default_role(&self) -> Role {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).default_role
    }

    pub fn peers(&self) -> Vec<PeerInfo> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).roster()
    }

    pub fn awareness(&self) -> Vec<AwarenessState> {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .awareness_list()
    }

    pub fn set_allow_save_copy(&self, allow: bool) {
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.engine.set_allow_save_copy(allow);
        st.broadcast_roster();
    }

    pub fn set_default_role(&self, role: Role) {
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.default_role = least_privileged(role, Role::Edit);
    }

    pub fn set_peer_role(&self, peer_id: &str, role: Role) -> bool {
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let role = if role == Role::Host { Role::Edit } else { role };
        if st.engine.set_peer_role(peer_id, role) {
            st.broadcast_roster();
            true
        } else {
            false
        }
    }

    /// Revokes `peer_id`, rotates the room key (`epoch + 1`) for all remaining peers, and closes
    /// the revoked peer's transport (BUILD §9, HANDOFF-3 Milestone 5).
    pub fn revoke_peer(&self, peer_id: &str) -> Result<u32, String> {
        let new_key = RoomKey::generate().map_err(|e| e.to_string())?;
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let new_epoch = st.cipher.epoch() + 1;

        // 1. Tell the revoked peer it has been removed, then drop its link.
        st.send_wire(
            peer_id,
            &WireMsg::Control(ControlMsg::Revoked {
                reason: "Access revoked by host".into(),
            }),
        );
        if let Some(mut link) = st.peers.remove(peer_id)
            && let Some(stop) = link.stop.take()
        {
            let _ = stop.send(());
        }
        st.engine.remove_peer(peer_id);

        // 2. Deliver the fresh room key to every remaining peer under the current epoch key.
        let rotate_msg = WireMsg::Control(ControlMsg::KeyRotate {
            new_epoch,
            new_key: new_key.to_base64url(),
            revoked_peer_id: peer_id.to_owned(),
        });
        st.dispatch_outbound(vec![Outbound {
            to: None,
            skip: None,
            msg: rotate_msg,
        }]);

        // 3. Switch the host cipher to the new epoch & key immediately, still opening packets the
        //    remaining peers sealed before they saw KeyRotate for a short grace window. Those are
        //    accepted only on connections that were registered before (see run_host_peer_loop),
        //    and the revoked peer's connection is already closed.
        st.cipher.rotate_with_grace(&new_key, new_epoch, ROTATION_GRACE);
        st.room_key = new_key;
        let _ = st.events.send(RoomEvent::KeyRotated { epoch: new_epoch });
        st.broadcast_roster();
        Ok(new_epoch)
    }

    pub fn send_awareness(&self, state: AwarenessState) {
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.dispatch_outbound(vec![Outbound {
            to: None,
            skip: None,
            msg: WireMsg::Awareness(state),
        }]);
    }
}

impl<S: ProjectStore> Drop for RoomHost<S> {
    fn drop(&mut self) {
        let _ = self.store.with_project(|p| {
            p.remove_sync_sink(self.sink_id);
            Ok(())
        });
        if let Some(stop) = self.stop_lan.take() {
            let _ = stop.send(());
        }
        if let Some(stop) = self.stop_relay.take() {
            let _ = stop.send(());
        }
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        for (_, mut link) in st.peers.drain() {
            if let Some(stop) = link.stop.take() {
                let _ = stop.send(());
            }
        }
    }
}

async fn run_host_peer_loop<S: ProjectStore>(
    store: Arc<S>,
    shared: Arc<Mutex<HostShared>>,
    hint_peer_id: Option<String>,
    tx: mpsc::UnboundedSender<Vec<u8>>,
    mut rx: mpsc::UnboundedReceiver<Vec<u8>>,
    mut stop: Option<oneshot::Sender<()>>,
) {
    let mut registered_peer: Option<String> = None;

    while let Some(pkt) = rx.recv().await {
        let decoded = {
            let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
            match st.cipher.open_any(&pkt) {
                // Previous-epoch packets only from connections admitted before the rotation.
                Ok(o) if o.previous_epoch && registered_peer.as_deref() != Some(o.sender.as_str()) => None,
                Ok(o) => WireMsg::decode(&o.plaintext).ok().map(|m| (o.sender, m)),
                Err(e) => {
                    tracing::debug!(?e, "host dropped invalid/unauthenticated packet");
                    None
                }
            }
        };
        let Some((sender, msg)) = decoded else {
            continue;
        };

        // First packet from a guest must be ControlMsg::Hello; one per connection (D-155).
        if let WireMsg::Control(ControlMsg::Hello {
            peer_id,
            name,
            colour,
            requested_role,
            grant,
        }) = msg
        {
            if registered_peer.is_some() {
                tracing::debug!("host ignored a repeated Hello on an admitted connection");
                continue;
            }
            let pid = if peer_id.is_empty() {
                hint_peer_id.clone().unwrap_or_else(|| sender.clone())
            } else {
                peer_id
            };
            // The admission decision: identity bound to the packet sender, unique in the room, and
            // a role no higher than the invite's host-minted grant.
            let admitted = {
                let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
                let refuse = if pid != sender {
                    Some("peer id does not match its packets")
                } else if pid == st.host_info.peer_id || st.peers.contains_key(&pid) {
                    Some("peer id already in use in this room")
                } else {
                    None
                };
                let granted = st
                    .grants
                    .verify(&st.room_id, &grant, &["edit", "comment", "view"])
                    .and_then(Role::parse_guest);
                match (refuse, granted) {
                    (None, Some(g)) => Some(least_privileged(g, requested_role)),
                    _ => {
                        let reason = refuse.unwrap_or("invite link is invalid or has expired").to_owned();
                        st.send_on(&tx, &WireMsg::Control(ControlMsg::Revoked { reason }));
                        None
                    }
                }
            };
            let Some(assigned_role) = admitted else {
                break;
            };
            let peer_info = PeerInfo {
                peer_id: pid.clone(),
                name,
                colour,
                role: assigned_role,
                online: true,
            };

            let handshake = {
                let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
                st.peers.insert(
                    pid.clone(),
                    PeerLink {
                        tx: tx.clone(),
                        stop: stop.take(),
                    },
                );
                st.engine.add_peer(peer_info);
                registered_peer = Some(pid.clone());
                let welcome = ControlMsg::Welcome {
                    room_id: st.room_id.clone(),
                    project_id: st.project_id.clone(),
                    project_name: st.project_name.clone(),
                    assigned_role,
                    allow_save_copy: st.engine.allow_save_copy(),
                    epoch: st.cipher.epoch(),
                    peers: st.roster(),
                };
                st.send_wire(&pid, &WireMsg::Control(welcome));
                st.broadcast_roster();
                store.with_project(|p| {
                    st.engine
                        .handshake_start(p, &pid)
                        .map_err(|e| e.to_string())
                })
            };
            if let Ok(items) = handshake {
                let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
                st.dispatch_outbound(items);
            }
            continue;
        }

        let Some(ref peer_id) = registered_peer else {
            continue;
        };
        if sender != *peer_id {
            continue;
        }

        let handled = {
            let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
            store.with_project(|p| {
                st.engine
                    .handle(p, peer_id, msg)
                    .map_err(|e| e.to_string())
            })
        };
        if let Ok(h) = handled {
            let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
            if !h.outbound.is_empty() {
                st.dispatch_outbound(h.outbound);
            }
            if !h.project_maps_changed.is_empty() {
                let _ = st.events.send(RoomEvent::ProjectSynced {
                    maps: h.project_maps_changed,
                });
            }
            if let Some(page_id) = h.page_changed {
                let _ = st.events.send(RoomEvent::PageSynced { page_id });
            }
            if let Some(aw) = h.awareness_updated {
                let _ = st.events.send(RoomEvent::AwarenessUpdated(aw));
            }
            if let Some(ControlMsg::Bye { .. }) = h.control {
                break;
            }
        }
    }

    if let Some(pid) = registered_peer {
        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
        st.peers.remove(&pid);
        st.engine.remove_peer(&pid);
        let _ = st.events.send(RoomEvent::PeerLeft(pid));
        st.broadcast_roster();
    }
}

/// Configuration for joining a room as a guest.
#[derive(Debug, Clone)]
pub struct GuestConfig {
    pub peer_id: String,
    pub display_name: String,
    pub colour: String,
    pub invite: InviteLink,
    /// Prefer WebRTC via `invite.relay_url` instead of LAN WebSocket (used in relay tests).
    pub prefer_relay: bool,
    /// Use loopback UDP candidates for WebRTC (for same-machine tests).
    pub webrtc_loopback: bool,
}

struct GuestShared {
    engine: SyncEngine,
    cipher: RoomCipher,
    tx: mpsc::UnboundedSender<Vec<u8>>,
    events: mpsc::UnboundedSender<RoomEvent>,
}

impl GuestShared {
    fn send_wire(&mut self, msg: &WireMsg) {
        let Ok(plain) = msg.encode() else { return };
        if let Ok(pkt) = self.cipher.seal(&plain) {
            let _ = self.tx.send(pkt);
        }
    }
}

/// Active multiplayer room joined as a guest.
pub struct RoomGuest<S: ProjectStore> {
    store: Arc<S>,
    shared: Arc<Mutex<GuestShared>>,
    sink_id: u64,
    stop_transport: Option<oneshot::Sender<()>>,
}

impl<S: ProjectStore> RoomGuest<S> {
    pub async fn join(
        store: Arc<S>,
        cfg: GuestConfig,
    ) -> Result<(Self, mpsc::UnboundedReceiver<RoomEvent>), String> {
        let room_key =
            RoomKey::from_base64url(&cfg.invite.room_key).map_err(|e| e.to_string())?;
        // A fresh id per join: the host's replay windows remember every (sender, epoch) it has
        // seen, so reusing an id would make a rejoin's first packets look like replays (D-155).
        let session_peer = session_peer_id(&cfg.peer_id)?;
        let cipher = RoomCipher::new(&session_peer, &room_key, cfg.invite.epoch)
            .map_err(|e| e.to_string())?;
        let engine = SyncEngine::new(&session_peer, cfg.invite.role);

        // Choose transport: direct LAN WebSocket unless `prefer_relay` or LAN unavailable.
        let (tx, mut rx, stop) = if !cfg.prefer_relay
            && let Some(ref lan) = cfg.invite.lan_addr
        {
            let url = format!("ws://{lan}/");
            match tokio_tungstenite::connect_async(&url).await {
                Ok((ws, _)) => bridge_ws(ws),
                Err(lan_err) => {
                    if let Some(ref relay) = cfg.invite.relay_url {
                        let ch = connect_via_relay(
                            relay,
                            &cfg.invite.room_id,
                            &session_peer,
                            cfg.webrtc_loopback,
                        )
                        .await?;
                        (ch.tx, ch.rx, ch.stop)
                    } else {
                        return Err(format!("connect lan {url}: {lan_err}"));
                    }
                }
            }
        } else if let Some(ref relay) = cfg.invite.relay_url {
            let ch = connect_via_relay(
                relay,
                &cfg.invite.room_id,
                &session_peer,
                cfg.webrtc_loopback,
            )
            .await?;
            (ch.tx, ch.rx, ch.stop)
        } else {
            return Err("invite link has neither a LAN address nor a relay URL".into());
        };

        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let shared = Arc::new(Mutex::new(GuestShared {
            engine,
            cipher,
            tx,
            events: ev_tx,
        }));

        // Register SyncSink on the guest's Project to push local edits (when role allows).
        let (local_tx, mut local_rx) = mpsc::unbounded_channel::<(String, String, Vec<u8>)>();
        let sink_id = store.with_project(|p| {
            let id = p.add_sync_sink(Box::new(move |doc_id, origin, update| {
                local_tx
                    .send((doc_id.to_owned(), origin.to_owned(), update.to_vec()))
                    .is_ok()
            }));
            Ok(id)
        })?;
        {
            let sh = shared.clone();
            tokio::spawn(async move {
                while let Some((doc_id, origin, update)) = local_rx.recv().await {
                    let mut st = sh.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(ob) = st.engine.on_local_update(&doc_id, &origin, &update) {
                        st.send_wire(&ob.msg);
                    }
                }
            });
        }

        // Send encrypted Hello.
        {
            let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
            st.send_wire(&WireMsg::Control(ControlMsg::Hello {
                peer_id: session_peer.clone(),
                name: cfg.display_name.clone(),
                colour: cfg.colour.clone(),
                requested_role: cfg.invite.role,
                grant: cfg.invite.grant.clone(),
            }));
        }

        // Spawn reader loop.
        let (welcomed_tx, welcomed_rx) = oneshot::channel::<Result<(), String>>();
        {
            let sh = shared.clone();
            let st_store = store.clone();
            tokio::spawn(async move {
                let mut welcomed_tx = Some(welcomed_tx);
                while let Some(pkt) = rx.recv().await {
                    let decoded = {
                        let mut st = sh.lock().unwrap_or_else(|e| e.into_inner());
                        match st.cipher.open(&pkt) {
                            Ok((sender, plain)) => {
                                WireMsg::decode(&plain).ok().map(|m| (sender, m))
                            }
                            Err(e) => {
                                tracing::debug!(?e, "guest dropped invalid packet");
                                None
                            }
                        }
                    };
                    let Some((sender, msg)) = decoded else {
                        continue;
                    };
                    let handled = {
                        let mut st = sh.lock().unwrap_or_else(|e| e.into_inner());
                        st_store.with_project(|p| {
                            st.engine.handle(p, &sender, msg).map_err(|e| e.to_string())
                        })
                    };
                    let Ok(h) = handled else { continue };
                    let mut st = sh.lock().unwrap_or_else(|e| e.into_inner());
                    for ob in h.outbound {
                        st.send_wire(&ob.msg);
                    }
                    if !h.project_maps_changed.is_empty() {
                        let _ = st.events.send(RoomEvent::ProjectSynced {
                            maps: h.project_maps_changed,
                        });
                    }
                    if let Some(page_id) = h.page_changed {
                        let _ = st.events.send(RoomEvent::PageSynced { page_id });
                    }
                    if let Some(aw) = h.awareness_updated {
                        let _ = st.events.send(RoomEvent::AwarenessUpdated(aw));
                    }
                    if let Some(ctrl) = h.control {
                        match ctrl {
                            ControlMsg::Welcome {
                                assigned_role,
                                allow_save_copy,
                                peers,
                                ..
                            } => {
                                let _ = st.events.send(RoomEvent::RoleChanged(assigned_role));
                                let _ = st.events.send(RoomEvent::PeersChanged {
                                    peers,
                                    allow_save_copy,
                                });
                                // Start guest-side y-sync handshake.
                                if let Ok(items) = st_store.with_project(|p| {
                                    st.engine
                                        .handshake_start(p, &sender)
                                        .map_err(|e| e.to_string())
                                }) {
                                    for ob in items {
                                        st.send_wire(&ob.msg);
                                    }
                                }
                                if let Some(tx) = welcomed_tx.take() {
                                    let _ = tx.send(Ok(()));
                                }
                            }
                            ControlMsg::PeerRoster {
                                peers,
                                allow_save_copy,
                            } => {
                                let role = st.engine.local_role();
                                let _ = st.events.send(RoomEvent::RoleChanged(role));
                                let _ = st.events.send(RoomEvent::PeersChanged {
                                    peers,
                                    allow_save_copy,
                                });
                            }
                            ControlMsg::KeyRotate {
                                new_epoch,
                                new_key,
                                ..
                            } => {
                                if let Ok(k) = RoomKey::from_base64url(&new_key) {
                                    st.cipher.rotate(&k, new_epoch);
                                    let _ =
                                        st.events.send(RoomEvent::KeyRotated { epoch: new_epoch });
                                }
                            }
                            ControlMsg::Revoked { reason } => {
                                let _ = st.events.send(RoomEvent::Revoked(reason.clone()));
                                if let Some(tx) = welcomed_tx.take() {
                                    let _ = tx.send(Err(reason));
                                }
                                return;
                            }
                            _ => {}
                        }
                    }
                }
                let st = sh.lock().unwrap_or_else(|e| e.into_inner());
                let _ = st
                    .events
                    .send(RoomEvent::Disconnected("connection closed".into()));
                if let Some(tx) = welcomed_tx.take() {
                    let _ = tx.send(Err("disconnected before welcome".into()));
                }
            });
        }

        tokio::time::timeout(std::time::Duration::from_secs(15), welcomed_rx)
            .await
            .map_err(|_| "timed out waiting for room welcome".to_owned())?
            .map_err(|_| "room task closed".to_owned())??;

        Ok((
            Self {
                store,
                shared,
                sink_id,
                stop_transport: Some(stop),
            },
            ev_rx,
        ))
    }

    /// This join's peer id: the configured id plus a per-session suffix.
    pub fn peer_id(&self) -> String {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .local_peer()
            .to_owned()
    }

    pub fn role(&self) -> Role {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .local_role()
    }

    pub fn epoch(&self) -> u32 {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cipher
            .epoch()
    }

    pub fn allow_save_copy(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .allow_save_copy()
    }

    pub fn peers(&self) -> Vec<PeerInfo> {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .peers()
    }

    pub fn awareness(&self) -> Vec<AwarenessState> {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .awareness_list()
    }

    pub fn send_awareness(&self, state: AwarenessState) {
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.send_wire(&WireMsg::Awareness(state));
    }
}

impl<S: ProjectStore> Drop for RoomGuest<S> {
    fn drop(&mut self) {
        let _ = self.store.with_project(|p| {
            p.remove_sync_sink(self.sink_id);
            Ok(())
        });
        {
            let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            let pid = st.engine.local_peer().to_owned();
            st.send_wire(&WireMsg::Control(ControlMsg::Bye { peer_id: pid }));
        }
        if let Some(stop) = self.stop_transport.take() {
            let _ = stop.send(());
        }
    }
}

/// `<base>.<8 hex>`: unique per join, still readable as the configured id in logs.
fn session_peer_id(base: &str) -> Result<String, String> {
    let mut b = [0u8; 4];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    let base: String = base.chars().take(100).collect();
    Ok(format!("{base}.{:02x}{:02x}{:02x}{:02x}", b[0], b[1], b[2], b[3]))
}

fn bridge_ws<S>(
    ws: tokio_tungstenite::WebSocketStream<S>,
) -> (
    mpsc::UnboundedSender<Vec<u8>>,
    mpsc::UnboundedReceiver<Vec<u8>>,
    oneshot::Sender<()>,
)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (mut sink, mut stream) = ws.split();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let (in_tx, in_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut stop_rx => {
                    while let Ok(pkt) = out_rx.try_recv() {
                        if sink.send(WsMsg::Binary(pkt.into())).await.is_err() {
                            break;
                        }
                    }
                    let _ = sink.close().await;
                    break;
                }
                maybe = out_rx.recv() => {
                    let Some(pkt) = maybe else {
                        let _ = sink.close().await;
                        break;
                    };
                    if sink.send(WsMsg::Binary(pkt.into())).await.is_err() {
                        break;
                    }
                }
                next = stream.next() => {
                    match next {
                        Some(Ok(WsMsg::Binary(data))) => {
                            if in_tx.send(data.to_vec()).is_err() {
                                break;
                            }
                        }
                        Some(Ok(WsMsg::Ping(p))) => {
                            let _ = sink.send(WsMsg::Pong(p)).await;
                        }
                        Some(Ok(WsMsg::Close(_))) | None | Some(Err(_)) => break,
                        _ => {}
                    }
                }
            }
        }
    });

    (out_tx, in_rx, stop_tx)
}
