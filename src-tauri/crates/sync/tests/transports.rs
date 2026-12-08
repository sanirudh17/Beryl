// SPDX-License-Identifier: AGPL-3.0-only
//! End-to-end transport tests for Step 9b Milestones 3 & 4:
//! - LAN rooms over real TCP/WebSocket: live bidirectional sync, awareness, view-only refusal,
//!   and per-peer revocation with epoch key rotation.
//! - Internet rooms over real `str0m` WebRTC data channels signalled through `beryl-relay`:
//!   live convergence + relay wiretap proving the relay sees SDP/ICE only (zero keys, zero content).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use beryl_core::model::FrameBox;
use beryl_core::ops::{Op, OpsRequest, Position};
use beryl_core::project::Project;
use beryl_relay::RelayState;
use beryl_sync::{
    AwarenessState, GuestConfig, HostConfig, MdnsAdvertiser, Point, Role, RoomEvent, RoomGuest,
    RoomHost,
};
use tempfile::tempdir;

async fn wait_until<F>(timeout: Duration, mut cond: F) -> bool
where
    F: FnMut() -> bool,
{
    let deadline = tokio::time::Instant::now() + timeout;
    while tokio::time::Instant::now() < deadline {
        if cond() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    cond()
}

#[tokio::test]
async fn lan_room_live_sync_awareness_and_key_rotating_revocation() {
    let dir_h = tempdir().unwrap();
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();

    let mut proj_h = Project::create(dir_h.path(), "LanCanvas").unwrap();
    let page_id = proj_h.pages()[0].id.clone();
    let frame_id = proj_h
        .create_frame(
            &page_id,
            "user:host",
            Some("Landing"),
            FrameBox { x: 0.0, y: 0.0, w: 1200.0, h: 800.0 },
        )
        .unwrap();
    let pid_str = proj_h.info().id;

    let store_h = Arc::new(Mutex::new(proj_h));
    let store_a = Arc::new(Mutex::new(
        Project::create_blank(dir_a.path(), "LanCanvas", &pid_str).unwrap(),
    ));
    let store_b = Arc::new(Mutex::new(
        Project::create_blank(dir_b.path(), "LanCanvas", &pid_str).unwrap(),
    ));

    let (host, _host_ev) = RoomHost::start(
        store_h.clone(),
        HostConfig {
            room_id: "lan-test-1".into(),
            peer_id: "peer-host".into(),
            display_name: "Anirudh".into(),
            colour: "#2068cb".into(),
            default_role: Role::Edit,
            allow_save_copy: false,
            lan_bind: "127.0.0.1:0".parse().unwrap(),
            advertise_mdns: false,
            relay_url: None,
            webrtc_loopback: true,
        },
    )
    .await
    .unwrap();

    let invite_edit = host.invite_link(Role::Edit);

    let (guest_a, mut ev_a) = RoomGuest::join(
        store_a.clone(),
        GuestConfig {
            peer_id: "peer-alice".into(),
            display_name: "Alice".into(),
            colour: "#0ca678".into(),
            invite: invite_edit.clone(),
            prefer_relay: false,
            webrtc_loopback: true,
        },
    )
    .await
    .unwrap();

    let (guest_b, mut ev_b) = RoomGuest::join(
        store_b.clone(),
        GuestConfig {
            peer_id: "peer-bob".into(),
            display_name: "Bob".into(),
            colour: "#e8590c".into(),
            invite: invite_edit,
            prefer_relay: false,
            webrtc_loopback: true,
        },
    )
    .await
    .unwrap();

    // Both guests sync the host's initial page & frame.
    assert!(
        wait_until(Duration::from_secs(5), || {
            store_a
                .lock()
                .unwrap()
                .html(&page_id, &frame_id, false)
                .is_ok()
                && store_b
                    .lock()
                    .unwrap()
                    .html(&page_id, &frame_id, false)
                    .is_ok()
        })
        .await,
        "initial frame synced to both LAN guests"
    );

    // Live edit from Alice reaches Host AND Bob.
    store_a
        .lock()
        .unwrap()
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p>From Alice on LAN</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:alice",
        )
        .unwrap();

    assert!(
        wait_until(Duration::from_secs(5), || {
            store_h
                .lock()
                .unwrap()
                .html(&page_id, &frame_id, false)
                .is_ok_and(|h| h.contains("From Alice on LAN"))
                && store_b
                    .lock()
                    .unwrap()
                    .html(&page_id, &frame_id, false)
                    .is_ok_and(|h| h.contains("From Alice on LAN"))
        })
        .await,
        "Alice's edit propagated to Host and Bob"
    );

    // Awareness (live cursor) from Alice reaches Host and Bob.
    guest_a.send_awareness(AwarenessState {
        peer_id: guest_a.peer_id(),
        name: "Alice".into(),
        colour: "#0ca678".into(),
        role: Role::Edit,
        page: Some(page_id.clone()),
        cursor: Some(Point { x: 420.0, y: 180.0 }),
        selection: vec![frame_id.clone()],
        viewport: None,
        agents: vec![],
        updated_at: 1,
    });
    let alice_id = guest_a.peer_id();
    assert!(alice_id.starts_with("peer-alice."), "session id keeps the configured prefix");
    assert!(
        wait_until(Duration::from_secs(3), || {
            host.awareness()
                .iter()
                .any(|a| a.peer_id == alice_id && a.cursor == Some(Point { x: 420.0, y: 180.0 }))
                && guest_b
                    .awareness()
                    .iter()
                    .any(|a| a.peer_id == alice_id && a.cursor == Some(Point { x: 420.0, y: 180.0 }))
        })
        .await,
        "awareness cursor propagated to Host and Bob"
    );

    // Revoke Bob -> Host rotates key (epoch 0 -> 1); Alice rotates seamlessly; Bob is revoked!
    let new_epoch = host.revoke_peer(&guest_b.peer_id()).unwrap();
    assert_eq!(new_epoch, 1);

    let bob_revoked = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(ev) = ev_b.recv().await {
            if matches!(ev, RoomEvent::Revoked(_)) {
                return true;
            }
        }
        false
    })
    .await
    .unwrap_or(false);
    assert!(bob_revoked, "Bob received Revoked event");

    let alice_rotated = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(ev) = ev_a.recv().await {
            if matches!(ev, RoomEvent::KeyRotated { epoch: 1 }) {
                return true;
            }
        }
        false
    })
    .await
    .unwrap_or(false);
    assert!(alice_rotated, "Alice rotated to epoch 1");
    assert_eq!(guest_a.epoch(), 1);

    // After key rotation, Host's new edit reaches Alice (epoch 1) and NOT Bob!
    store_h
        .lock()
        .unwrap()
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p>Secret after rotation</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:host",
        )
        .unwrap();

    assert!(
        wait_until(Duration::from_secs(5), || {
            store_a
                .lock()
                .unwrap()
                .html(&page_id, &frame_id, false)
                .is_ok_and(|h| h.contains("Secret after rotation"))
        })
        .await,
        "Alice received post-rotation edit under epoch 1"
    );
    assert!(
        !store_b
            .lock()
            .unwrap()
            .html(&page_id, &frame_id, false)
            .unwrap()
            .contains("Secret after rotation"),
        "revoked Bob never received post-rotation content"
    );
}

#[tokio::test]
async fn internet_webrtc_str0m_room_syncs_and_relay_sees_only_sdp() {
    let dir_h = tempdir().unwrap();
    let dir_g = tempdir().unwrap();

    // Wiretap every message touching beryl-relay.
    let seen_by_relay: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen_clone = seen_by_relay.clone();
    let relay_state = RelayState::with_audit(Arc::new(move |raw| {
        seen_clone.lock().unwrap().push(raw.to_owned());
    }));
    let relay_addr = beryl_relay::spawn("127.0.0.1:0".parse().unwrap(), relay_state)
        .await
        .unwrap();
    let relay_url = format!("ws://{relay_addr}/ws");

    let mut proj_h = Project::create(dir_h.path(), "InternetCanvas").unwrap();
    let page_id = proj_h.pages()[0].id.clone();
    let secret_phrase = "CONFIDENTIAL_CANVAS_HEADLINE_98765";
    let frame_id = proj_h
        .create_frame(
            &page_id,
            "user:host",
            Some("SecretFrame"),
            FrameBox { x: 0.0, y: 0.0, w: 1000.0, h: 700.0 },
        )
        .unwrap();
    proj_h
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: format!("<h1>{secret_phrase}</h1>"),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:host",
        )
        .unwrap();
    let pid_str = proj_h.info().id;

    let store_h = Arc::new(Mutex::new(proj_h));
    let store_g = Arc::new(Mutex::new(
        Project::create_blank(dir_g.path(), "InternetCanvas", &pid_str).unwrap(),
    ));

    let (host, _ev_h) = RoomHost::start(
        store_h.clone(),
        HostConfig {
            room_id: "rtc-room-1".into(),
            peer_id: "peer-host".into(),
            display_name: "Host".into(),
            colour: "#2068cb".into(),
            default_role: Role::Edit,
            allow_save_copy: true,
            lan_bind: "127.0.0.1:0".parse().unwrap(),
            advertise_mdns: false,
            relay_url: Some(relay_url.clone()),
            webrtc_loopback: true,
        },
    )
    .await
    .unwrap();

    // Give host a moment to finish joining relay.
    tokio::time::sleep(Duration::from_millis(100)).await;

    let invite = host.invite_link(Role::Edit);
    let room_key_str = invite.room_key.clone();

    // Force WebRTC via relay (ignoring LAN addr).
    let (_guest, _ev_g) = RoomGuest::join(
        store_g.clone(),
        GuestConfig {
            peer_id: "peer-remote".into(),
            display_name: "RemoteGuest".into(),
            colour: "#ae3ec9".into(),
            invite,
            prefer_relay: true,
            webrtc_loopback: true,
        },
    )
    .await
    .unwrap();

    // Wait for initial frame + secret headline to arrive over str0m WebRTC data channel!
    assert!(
        wait_until(Duration::from_secs(8), || {
            store_g
                .lock()
                .unwrap()
                .html(&page_id, &frame_id, false)
                .is_ok_and(|h| h.contains(secret_phrase))
        })
        .await,
        "guest synced canvas content over str0m WebRTC data channel"
    );

    // Guest writes back over str0m WebRTC!
    let guest_phrase = "GUEST_WEBRTC_REPLY_54321";
    store_g
        .lock()
        .unwrap()
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: format!("<p>{guest_phrase}</p>"),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:remote",
        )
        .unwrap();

    assert!(
        wait_until(Duration::from_secs(8), || {
            store_h
                .lock()
                .unwrap()
                .html(&page_id, &frame_id, false)
                .is_ok_and(|h| h.contains(guest_phrase))
        })
        .await,
        "host received guest edit over str0m WebRTC data channel"
    );

    // Audit the relay wiretap: SDP/ICE signalling happened, NEVER room key or plaintext content!
    let logs = seen_by_relay.lock().unwrap();
    assert!(
        logs.iter().any(|s| s.contains("offer")) && logs.iter().any(|s| s.contains("answer")),
        "relay relayed WebRTC offer and answer"
    );
    for msg in logs.iter() {
        assert!(!msg.contains(&room_key_str), "room key leaked to relay!");
        assert!(!msg.contains(secret_phrase), "host content leaked to relay!");
        assert!(!msg.contains(guest_phrase), "guest content leaked to relay!");
        assert!(!msg.contains("SecretFrame"), "frame name leaked to relay!");
    }
}

#[test]
fn mdns_advertiser_starts_and_drops_cleanly() {
    let adv = MdnsAdvertiser::start("mdns-test", "Demo Project", "Anirudh", 49123);
    assert!(adv.is_ok(), "mdns advertiser started: {:?}", adv.err());
    drop(adv);
}
