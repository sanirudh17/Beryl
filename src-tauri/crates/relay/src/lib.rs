// SPDX-License-Identifier: AGPL-3.0-only
//! `beryl-relay`: tiny optional self-hostable WebRTC signalling server (BUILD §9, D-060).
//!
//! Relays SDP offers/answers and ICE candidates between peers that share a `roomId`.
//! It has no accounts, no database, and never sees room keys (which stay in invite URL
//! fragments) or unencrypted canvas content.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

type Tx = mpsc::UnboundedSender<String>;

/// Optional test/audit observer that inspects raw JSON strings routed by the relay.
pub type AuditHook = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct Room {
    peers: HashMap<String, (bool, Tx)>,
}

#[derive(Clone, Default)]
pub struct RelayState {
    rooms: Arc<Mutex<HashMap<String, Room>>>,
    audit: Option<AuditHook>,
}

impl RelayState {
    pub fn with_audit(hook: AuditHook) -> Self {
        Self {
            rooms: Arc::default(),
            audit: Some(hook),
        }
    }
}

/// Signalling envelope exchanged over `GET /ws`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SignalMsg {
    /// Join a signalling room as host or guest.
    Join {
        #[serde(rename = "roomId")]
        room_id: String,
        #[serde(rename = "peerId")]
        peer_id: String,
        #[serde(rename = "isHost", default)]
        is_host: bool,
    },
    /// Forward an opaque WebRTC SDP/ICE payload (or encrypted fallback) to `to`.
    Signal {
        #[serde(rename = "roomId")]
        room_id: String,
        from: String,
        to: String,
        payload: serde_json::Value,
    },
    /// Sent by the relay to the joining peer listing peers already in the room.
    Peers {
        #[serde(rename = "roomId")]
        room_id: String,
        peers: Vec<RelayPeer>,
    },
    /// Broadcast by the relay when another peer joins the room.
    PeerJoined {
        #[serde(rename = "roomId")]
        room_id: String,
        peer: RelayPeer,
    },
    /// Sent by the relay when it refuses a `Join` (the peer id is already connected in that
    /// room, so a stranger cannot take over another peer's signalling; D-155).
    Refused {
        #[serde(rename = "roomId")]
        room_id: String,
        reason: String,
    },
    /// Broadcast by the relay when a peer disconnects.
    PeerLeft {
        #[serde(rename = "roomId")]
        room_id: String,
        #[serde(rename = "peerId")]
        peer_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelayPeer {
    #[serde(rename = "peerId")]
    pub peer_id: String,
    #[serde(rename = "isHost")]
    pub is_host: bool,
}

pub fn router(state: RelayState) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/ws", get(ws_upgrade))
        .with_state(state)
}

/// Spawns the relay on `addr` (use `127.0.0.1:0` for ephemeral test ports) and returns the bound address.
pub async fn spawn(addr: SocketAddr, state: RelayState) -> std::io::Result<SocketAddr> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let bound = listener.local_addr()?;
    let app = router(state);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(bound)
}

async fn ws_upgrade(ws: WebSocketUpgrade, State(state): State<RelayState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: RelayState) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();

    let writer = tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    let mut joined: Option<(String, String)> = None;

    while let Some(Ok(msg)) = stream.next().await {
        let Message::Text(raw) = msg else {
            continue;
        };
        if let Some(hook) = &state.audit {
            hook(&raw);
        }
        let Ok(parsed) = serde_json::from_str::<SignalMsg>(&raw) else {
            continue;
        };
        match parsed {
            SignalMsg::Join {
                room_id,
                peer_id,
                is_host,
            } => {
                if joined.is_some()
                    || room_id.is_empty()
                    || peer_id.is_empty()
                    || room_id.len() > 128
                    || peer_id.len() > 128
                {
                    continue;
                }
                let mut rooms = state.rooms.lock().unwrap_or_else(|e| e.into_inner());
                let room = rooms.entry(room_id.clone()).or_default();
                if room.peers.contains_key(&peer_id) {
                    if let Ok(text) = serde_json::to_string(&SignalMsg::Refused {
                        room_id: room_id.clone(),
                        reason: "peer id already connected in this room".into(),
                    }) {
                        let _ = tx.send(text);
                    }
                    continue;
                }
                let existing: Vec<RelayPeer> = room
                    .peers
                    .iter()
                    .filter(|(id, _)| id.as_str() != peer_id.as_str())
                    .map(|(id, (h, _))| RelayPeer {
                        peer_id: id.clone(),
                        is_host: *h,
                    })
                    .collect();
                if let Ok(text) = serde_json::to_string(&SignalMsg::Peers {
                    room_id: room_id.clone(),
                    peers: existing,
                }) {
                    let _ = tx.send(text);
                }
                if let Ok(joined_msg) = serde_json::to_string(&SignalMsg::PeerJoined {
                    room_id: room_id.clone(),
                    peer: RelayPeer {
                        peer_id: peer_id.clone(),
                        is_host,
                    },
                }) {
                    for (id, (_, peer_tx)) in &room.peers {
                        if id != &peer_id {
                            let _ = peer_tx.send(joined_msg.clone());
                        }
                    }
                }
                room.peers.insert(peer_id.clone(), (is_host, tx.clone()));
                joined = Some((room_id, peer_id));
            }
            SignalMsg::Signal {
                room_id,
                to,
                payload,
                ..
            } => {
                let Some((ref my_room, ref my_peer)) = joined else {
                    continue;
                };
                if my_room != &room_id {
                    continue;
                }
                let target_tx = {
                    let rooms = state.rooms.lock().unwrap_or_else(|e| e.into_inner());
                    rooms
                        .get(&room_id)
                        .and_then(|r| r.peers.get(&to))
                        .map(|(_, t)| t.clone())
                };
                if let Some(target) = target_tx
                    && let Ok(fwd) = serde_json::to_string(&SignalMsg::Signal {
                        room_id,
                        from: my_peer.clone(),
                        to,
                        payload,
                    })
                {
                    let _ = target.send(fwd);
                }
            }
            _ => {}
        }
    }

    if let Some((room_id, peer_id)) = joined {
        let mut rooms = state.rooms.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(room) = rooms.get_mut(&room_id) {
            room.peers.remove(&peer_id);
            if let Ok(left) = serde_json::to_string(&SignalMsg::PeerLeft {
                room_id: room_id.clone(),
                peer_id,
            }) {
                for (_, peer_tx) in room.peers.values() {
                    let _ = peer_tx.send(left.clone());
                }
            }
            if room.peers.is_empty() {
                rooms.remove(&room_id);
            }
        }
    }
    writer.abort();
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_tungstenite::tungstenite::Message as WsMsg;

    async fn client(addr: SocketAddr) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
        tokio_tungstenite::connect_async(format!("ws://{addr}/ws")).await.unwrap().0
    }

    async fn next_json(
        ws: &mut tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    ) -> Option<serde_json::Value> {
        loop {
            let msg = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next()).await.ok()??.ok()?;
            if let WsMsg::Text(t) = msg {
                return serde_json::from_str(&t).ok();
            }
        }
    }

    fn join(room: &str, peer: &str, host: bool) -> WsMsg {
        WsMsg::Text(
            serde_json::json!({"type": "join", "roomId": room, "peerId": peer, "isHost": host})
                .to_string()
                .into(),
        )
    }

    /// Review fix (D-155): a second connection cannot take over a connected peer id, and the
    /// original keeps receiving its signals.
    #[tokio::test]
    async fn a_connected_peer_id_cannot_be_taken_over() {
        let addr = spawn("127.0.0.1:0".parse().unwrap(), RelayState::default()).await.unwrap();
        let mut host = client(addr).await;
        host.send(join("r1", "host", true)).await.unwrap();
        assert_eq!(next_json(&mut host).await.unwrap()["type"], "peers");

        let mut guest = client(addr).await;
        guest.send(join("r1", "guest", false)).await.unwrap();
        assert_eq!(next_json(&mut guest).await.unwrap()["type"], "peers");
        assert_eq!(next_json(&mut host).await.unwrap()["type"], "peer_joined");

        let mut thief = client(addr).await;
        thief.send(join("r1", "guest", false)).await.unwrap();
        let refused = next_json(&mut thief).await.unwrap();
        assert_eq!(refused["type"], "refused");

        // The host's offer still reaches the real guest, not the thief.
        let offer = serde_json::json!({"type": "signal", "roomId": "r1", "from": "host", "to": "guest", "payload": {"kind": "offer"}});
        host.send(WsMsg::Text(offer.to_string().into())).await.unwrap();
        assert_eq!(next_json(&mut guest).await.unwrap()["type"], "signal");
        assert!(next_json(&mut thief).await.is_none());
    }
}
