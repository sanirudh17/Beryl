// SPDX-License-Identifier: AGPL-3.0-only
//! Peer-to-peer WebRTC data channels using `str0m` (sans-IO, MIT/Apache-2.0) signalled over
//! `beryl-relay` (or any compatible WebSocket signalling server, BUILD §9, D-060).
//!
//! Only SDP offers/answers travel through the signalling server; all canvas sync and awareness
//! packets are encrypted end-to-end with `RoomCipher` (XChaCha20-Poly1305) before entering the
//! WebRTC data channel.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use str0m::channel::ChannelId;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message as WsMsg;

use crate::mdns::local_lan_ip;

const DATA_CHANNEL_LABEL: &str = "beryl-sync";

/// Signalling messages matching `beryl-relay`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum SignalMsg {
    Join {
        #[serde(rename = "roomId")]
        room_id: String,
        #[serde(rename = "peerId")]
        peer_id: String,
        #[serde(rename = "isHost", default)]
        is_host: bool,
    },
    Signal {
        #[serde(rename = "roomId")]
        room_id: String,
        from: String,
        to: String,
        payload: serde_json::Value,
    },
    Peers {
        #[serde(rename = "roomId")]
        room_id: String,
        peers: Vec<RelayPeer>,
    },
    PeerJoined {
        #[serde(rename = "roomId")]
        room_id: String,
        peer: RelayPeer,
    },
    PeerLeft {
        #[serde(rename = "roomId")]
        room_id: String,
        #[serde(rename = "peerId")]
        peer_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RelayPeer {
    #[serde(rename = "peerId")]
    peer_id: String,
    #[serde(rename = "isHost")]
    is_host: bool,
}

/// One live bidirectional binary channel backed by a `str0m` WebRTC data channel.
pub struct DataChannelHandle {
    pub tx: mpsc::UnboundedSender<Vec<u8>>,
    pub rx: mpsc::UnboundedReceiver<Vec<u8>>,
    pub stop: oneshot::Sender<()>,
}

/// Bind a UDP socket suitable for ICE host candidates (loopback for tests when `loopback_only`,
/// otherwise the local LAN IPv4 address with loopback fallback).
async fn bind_udp(loopback_only: bool) -> Result<(UdpSocket, SocketAddr), String> {
    let ip = if loopback_only {
        "127.0.0.1".parse().expect("loopback")
    } else {
        local_lan_ip().unwrap_or_else(|| "127.0.0.1".parse().expect("loopback"))
    };
    let sock = UdpSocket::bind(SocketAddr::new(ip, 0))
        .await
        .map_err(|e| format!("bind udp {ip}: {e}"))?;
    let addr = sock.local_addr().map_err(|e| format!("udp local addr: {e}"))?;
    Ok((sock, addr))
}

struct Str0mChannels {
    out_rx: mpsc::UnboundedReceiver<Vec<u8>>,
    in_tx: mpsc::UnboundedSender<Vec<u8>>,
    stop_rx: oneshot::Receiver<()>,
    open_tx: Option<oneshot::Sender<()>>,
}

/// Drives a `str0m::Rtc` instance over `sock`, forwarding binary data-channel messages between
/// `out_rx` (to remote) and `in_tx` (from remote). Signals `open_tx` once the channel opens.
fn spawn_str0m_loop(
    mut rtc: Rtc,
    sock: UdpSocket,
    local_addr: SocketAddr,
    mut channel_id: Option<ChannelId>,
    channels: Str0mChannels,
) {
    let Str0mChannels {
        mut out_rx,
        in_tx,
        mut stop_rx,
        mut open_tx,
    } = channels;
    tokio::spawn(async move {
        let mut buf = vec![0u8; 65535];
        let mut pending_send: Vec<Vec<u8>> = Vec::new();
        let mut channel_ready = false;

        loop {
            // Drain str0m outputs until it asks for a timeout.
            let timeout = loop {
                match rtc.poll_output() {
                    Ok(Output::Timeout(t)) => break t,
                    Ok(Output::Transmit(tx)) => {
                        let _ = sock.send_to(&tx.contents, tx.destination).await;
                    }
                    Ok(Output::Event(ev)) => match ev {
                        Event::ChannelOpen(cid, _label) => {
                            channel_id = Some(cid);
                            channel_ready = true;
                            if let Some(tx) = open_tx.take() {
                                let _ = tx.send(());
                            }
                            if let Some(mut ch) = rtc.channel(cid) {
                                for msg in pending_send.drain(..) {
                                    let _ = ch.write(true, &msg);
                                }
                            }
                        }
                        Event::ChannelData(cd) => {
                            if in_tx.send(cd.data).is_err() {
                                return;
                            }
                        }
                        Event::ChannelClose(_) => return,
                        Event::IceConnectionStateChange(
                            str0m::IceConnectionState::Disconnected,
                        ) => {
                            return;
                        }
                        _ => {}
                    },
                    Err(e) => {
                        tracing::debug!(?e, "str0m poll_output ended");
                        return;
                    }
                }
            };

            let now = Instant::now();
            let sleep_dur = timeout.saturating_duration_since(now).max(Duration::from_millis(1));

            tokio::select! {
                _ = &mut stop_rx => {
                    rtc.disconnect();
                    return;
                }
                _ = tokio::time::sleep(sleep_dur) => {
                    let _ = rtc.handle_input(Input::Timeout(Instant::now()));
                }
                recv = sock.recv_from(&mut buf) => {
                    if let Ok((n, src)) = recv
                        && let Ok(contents) = buf[..n].try_into()
                    {
                        let input = Input::Receive(
                            Instant::now(),
                            Receive {
                                proto: Protocol::Udp,
                                source: src,
                                destination: local_addr,
                                contents,
                            },
                        );
                        if let Err(e) = rtc.handle_input(input) {
                            tracing::debug!(?e, "str0m handle_input error");
                        }
                    }
                }
                maybe_msg = out_rx.recv() => {
                    let Some(msg) = maybe_msg else {
                        rtc.disconnect();
                        return;
                    };
                    if channel_ready && let Some(cid) = channel_id {
                        if let Some(mut ch) = rtc.channel(cid) {
                            let _ = ch.write(true, &msg);
                        }
                    } else {
                        pending_send.push(msg);
                    }
                }
            }
        }
    });
}

/// Connects to `relay_url` as the room host and spawns a `str0m` WebRTC data channel whenever a
/// remote guest joins the room, delivering each opened `(remote_peer_id, DataChannelHandle)` on
/// `incoming_tx`.
pub async fn start_relay_host(
    relay_url: String,
    room_id: String,
    host_peer_id: String,
    loopback_only: bool,
    incoming_tx: mpsc::UnboundedSender<(String, DataChannelHandle)>,
) -> Result<oneshot::Sender<()>, String> {
    let (ws, _) = tokio_tungstenite::connect_async(&relay_url)
        .await
        .map_err(|e| format!("connect relay {relay_url}: {e}"))?;
    let (mut sink, mut stream) = ws.split();

    let join = serde_json::to_string(&SignalMsg::Join {
        room_id: room_id.clone(),
        peer_id: host_peer_id.clone(),
        is_host: true,
    })
    .map_err(|e| e.to_string())?;
    sink.send(WsMsg::Text(join.into()))
        .await
        .map_err(|e| format!("relay join: {e}"))?;

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();

    tokio::spawn(async move {
        // Pending offers awaiting a guest's SDP answer, keyed by remote peer id.
        let mut pending: std::collections::HashMap<
            String,
            (
                Rtc,
                str0m::change::SdpPendingOffer,
                UdpSocket,
                SocketAddr,
                ChannelId,
            ),
        > = std::collections::HashMap::new();

        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                next = stream.next() => {
                    let Some(Ok(WsMsg::Text(raw))) = next else { break };
                    let Ok(msg) = serde_json::from_str::<SignalMsg>(&raw) else { continue };
                    match msg {
                        SignalMsg::PeerJoined { peer, .. } if !peer.is_host => {
                            // Create a str0m offer with a data channel for this guest.
                            let Ok((sock, local_addr)) = bind_udp(loopback_only).await else {
                                continue;
                            };
                            let mut rtc = Rtc::new(Instant::now());
                            if let Ok(cand) = Candidate::host(local_addr, "udp") {
                                rtc.add_local_candidate(cand);
                            }
                            let mut api = rtc.sdp_api();
                            let cid = api.add_channel(DATA_CHANNEL_LABEL.into());
                            let Some((offer, pend)) = api.apply() else { continue };
                            let sdp = offer.to_sdp_string();
                            let sig = SignalMsg::Signal {
                                room_id: room_id.clone(),
                                from: host_peer_id.clone(),
                                to: peer.peer_id.clone(),
                                payload: serde_json::json!({ "kind": "offer", "sdp": sdp }),
                            };
                            if let Ok(txt) = serde_json::to_string(&sig)
                                && sink.send(WsMsg::Text(txt.into())).await.is_ok()
                            {
                                pending.insert(peer.peer_id, (rtc, pend, sock, local_addr, cid));
                            }
                        }
                        SignalMsg::Signal { from, payload, .. } => {
                            if payload.get("kind").and_then(|v| v.as_str()) == Some("answer")
                                && let Some(sdp_str) = payload.get("sdp").and_then(|v| v.as_str())
                                && let Some((mut rtc, pend, sock, local_addr, cid)) = pending.remove(&from)
                                && let Ok(answer) = str0m::change::SdpAnswer::from_sdp_string(sdp_str)
                                && rtc.sdp_api().accept_answer(pend, answer).is_ok()
                            {
                                let (out_tx, out_rx) = mpsc::unbounded_channel();
                                let (in_tx, in_rx) = mpsc::unbounded_channel();
                                let (ch_stop_tx, ch_stop_rx) = oneshot::channel();
                                let (open_tx, open_rx) = oneshot::channel();
                                spawn_str0m_loop(
                                    rtc,
                                    sock,
                                    local_addr,
                                    Some(cid),
                                    Str0mChannels {
                                        out_rx,
                                        in_tx,
                                        stop_rx: ch_stop_rx,
                                        open_tx: Some(open_tx),
                                    },
                                );
                                let itx = incoming_tx.clone();
                                tokio::spawn(async move {
                                    if tokio::time::timeout(Duration::from_secs(15), open_rx)
                                        .await
                                        .is_ok()
                                    {
                                        let _ = itx.send((
                                            from,
                                            DataChannelHandle {
                                                tx: out_tx,
                                                rx: in_rx,
                                                stop: ch_stop_tx,
                                            },
                                        ));
                                    }
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    });

    Ok(stop_tx)
}

/// Connects to `relay_url` as a guest, completes the `str0m` WebRTC SDP handshake with the host,
/// and returns the opened `DataChannelHandle`.
pub async fn connect_via_relay(
    relay_url: &str,
    room_id: &str,
    guest_peer_id: &str,
    loopback_only: bool,
) -> Result<DataChannelHandle, String> {
    let (ws, _) = tokio_tungstenite::connect_async(relay_url)
        .await
        .map_err(|e| format!("connect relay {relay_url}: {e}"))?;
    let (mut sink, mut stream) = ws.split();

    let join = serde_json::to_string(&SignalMsg::Join {
        room_id: room_id.to_owned(),
        peer_id: guest_peer_id.to_owned(),
        is_host: false,
    })
    .map_err(|e| e.to_string())?;
    sink.send(WsMsg::Text(join.into()))
        .await
        .map_err(|e| format!("relay join: {e}"))?;

    // Wait for host's SDP offer.
    let (host_id, offer_sdp) = tokio::time::timeout(Duration::from_secs(15), async {
        while let Some(Ok(WsMsg::Text(raw))) = stream.next().await {
            let Ok(msg) = serde_json::from_str::<SignalMsg>(&raw) else {
                continue;
            };
            if let SignalMsg::Signal { from, payload, .. } = msg
                && payload.get("kind").and_then(|v| v.as_str()) == Some("offer")
                && let Some(sdp) = payload.get("sdp").and_then(|v| v.as_str())
            {
                return Ok((from, sdp.to_owned()));
            }
        }
        Err("relay closed before offer arrived".to_owned())
    })
    .await
    .map_err(|_| "timed out waiting for host WebRTC offer".to_owned())??;

    let (sock, local_addr) = bind_udp(loopback_only).await?;
    let mut rtc = Rtc::new(Instant::now());
    if let Ok(cand) = Candidate::host(local_addr, "udp") {
        rtc.add_local_candidate(cand);
    }
    let offer = str0m::change::SdpOffer::from_sdp_string(&offer_sdp)
        .map_err(|e| format!("parse sdp offer: {e}"))?;
    let answer = rtc
        .sdp_api()
        .accept_offer(offer)
        .map_err(|e| format!("accept sdp offer: {e}"))?;

    let sig = SignalMsg::Signal {
        room_id: room_id.to_owned(),
        from: guest_peer_id.to_owned(),
        to: host_id,
        payload: serde_json::json!({ "kind": "answer", "sdp": answer.to_sdp_string() }),
    };
    let txt = serde_json::to_string(&sig).map_err(|e| e.to_string())?;
    sink.send(WsMsg::Text(txt.into()))
        .await
        .map_err(|e| format!("send sdp answer: {e}"))?;

    let (out_tx, out_rx) = mpsc::unbounded_channel();
    let (in_tx, in_rx) = mpsc::unbounded_channel();
    let (stop_tx, stop_rx) = oneshot::channel();
    let (open_tx, open_rx) = oneshot::channel();

    spawn_str0m_loop(
        rtc,
        sock,
        local_addr,
        None,
        Str0mChannels {
            out_rx,
            in_tx,
            stop_rx,
            open_tx: Some(open_tx),
        },
    );

    tokio::time::timeout(Duration::from_secs(15), open_rx)
        .await
        .map_err(|_| "timed out waiting for WebRTC data channel to open".to_owned())?
        .map_err(|_| "WebRTC channel closed before opening".to_owned())?;

    Ok(DataChannelHandle {
        tx: out_tx,
        rx: in_rx,
        stop: stop_tx,
    })
}
