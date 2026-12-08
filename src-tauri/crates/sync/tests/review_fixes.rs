// SPDX-License-Identifier: AGPL-3.0-only
//! Regression tests for the Step 9 review fixes (D-155), over real LAN WebSockets:
//! - an invite's role is decided by its host-minted grant, never by the editable `?role=`;
//! - one Hello per connection, ids bound to their packets and unique in the room;
//! - leaving and rejoining in the same session works (fresh per-join peer ids);
//! - invites minted after a revocation carry the new epoch and work; old ones do not;
//! - updates sealed under the old epoch just before `KeyRotate` still land (grace window),
//!   but only on connections admitted before the rotation.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use beryl_core::model::FrameBox;
use beryl_core::ops::{Op, OpsRequest, Position};
use beryl_core::project::Project;
use beryl_sync::{
    ControlMsg, GuestConfig, HostConfig, InviteLink, Role, RoomCipher, RoomGuest, RoomHost,
    RoomKey, WireMsg,
};
use futures_util::{SinkExt, StreamExt};
use tempfile::{TempDir, tempdir};
use tokio_tungstenite::tungstenite::Message as WsMsg;
use yrs::updates::encoder::Encode;

type Store = Arc<Mutex<Project>>;

struct Fixture {
    _dirs: Vec<TempDir>,
    store_h: Store,
    host: RoomHost<Mutex<Project>>,
    page_id: String,
    frame_id: String,
    project_id: String,
}

async fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut cond: F) -> bool {
    let deadline = tokio::time::Instant::now() + timeout;
    while tokio::time::Instant::now() < deadline {
        if cond() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    cond()
}

async fn host_fixture(room: &str) -> Fixture {
    let dir = tempdir().unwrap();
    let mut p = Project::create(dir.path(), "ReviewCanvas").unwrap();
    let page_id = p.pages()[0].id.clone();
    let frame_id = p
        .create_frame(&page_id, "user:host", Some("Landing"), FrameBox { x: 0.0, y: 0.0, w: 800.0, h: 600.0 })
        .unwrap();
    let project_id = p.info().id;
    let store_h = Arc::new(Mutex::new(p));
    let (host, _ev) = RoomHost::start(
        store_h.clone(),
        HostConfig {
            room_id: room.into(),
            peer_id: "peer-host".into(),
            display_name: "Host".into(),
            colour: "#2068cb".into(),
            default_role: Role::View,
            allow_save_copy: false,
            lan_bind: "127.0.0.1:0".parse().unwrap(),
            advertise_mdns: false,
            relay_url: None,
            webrtc_loopback: true,
        },
    )
    .await
    .unwrap();
    Fixture { _dirs: vec![dir], store_h, host, page_id, frame_id, project_id }
}

fn blank(fx: &mut Fixture) -> Store {
    let dir = tempdir().unwrap();
    let p = Project::create_blank(dir.path(), "ReviewCanvas", &fx.project_id).unwrap();
    fx._dirs.push(dir);
    Arc::new(Mutex::new(p))
}

async fn join(store: Store, invite: InviteLink, id: &str) -> Result<RoomGuest<Mutex<Project>>, String> {
    let fut = RoomGuest::join(
        store,
        GuestConfig {
            peer_id: id.into(),
            display_name: id.into(),
            colour: "#0ca678".into(),
            invite,
            prefer_relay: false,
            webrtc_loopback: true,
        },
    );
    match tokio::time::timeout(Duration::from_secs(4), fut).await {
        Ok(r) => r.map(|(g, _ev)| g),
        Err(_) => Err("not admitted (timed out)".into()),
    }
}

fn insert_html(store: &Store, page: &str, frame: &str, html: &str, who: &str) {
    store
        .lock()
        .unwrap()
        .apply_ops(
            page,
            &OpsRequest {
                frame: frame.into(),
                rev: None,
                ops: vec![Op::InsertHtml { parent: frame.into(), html: html.into(), position: Position::Last }],
                mutation_id: None,
            },
            who,
        )
        .unwrap();
}

fn has_html(store: &Store, page: &str, frame: &str, needle: &str) -> bool {
    store.lock().unwrap().html(page, frame, false).is_ok_and(|h| h.contains(needle))
}

/// A hand-driven guest speaking the encrypted wire protocol directly, to send what the real
/// `RoomGuest` never would.
struct RawPeer {
    cipher: RoomCipher,
    ws: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
}

impl RawPeer {
    async fn connect(host: &RoomHost<Mutex<Project>>, sender: &str, invite: &InviteLink) -> RawPeer {
        let key = RoomKey::from_base64url(&invite.room_key).unwrap();
        let cipher = RoomCipher::new(sender, &key, invite.epoch).unwrap();
        let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/", host.lan_addr())).await.unwrap();
        RawPeer { cipher, ws }
    }

    async fn send(&mut self, msg: &WireMsg) {
        let pkt = self.cipher.seal(&msg.encode().unwrap()).unwrap();
        self.ws.send(WsMsg::Binary(pkt.into())).await.unwrap();
    }

    async fn hello(&mut self, peer_id: &str, requested: Role, grant: &str) {
        self.send(&WireMsg::Control(ControlMsg::Hello {
            peer_id: peer_id.into(),
            name: peer_id.into(),
            colour: "#e8590c".into(),
            requested_role: requested,
            grant: grant.into(),
        }))
        .await;
    }

    /// Waits for the first control message matching `pick` (others are skipped).
    async fn expect_control<T>(&mut self, mut pick: impl FnMut(&ControlMsg) -> Option<T>) -> Option<T> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            let next = tokio::time::timeout(left, self.ws.next()).await.ok()??;
            let Ok(WsMsg::Binary(data)) = next else { continue };
            let Ok((_, plain)) = self.cipher.open(&data) else { continue };
            if let Ok(WireMsg::Control(c)) = WireMsg::decode(&plain)
                && let Some(t) = pick(&c)
            {
                return Some(t);
            }
        }
    }
}

fn welcome_role(c: &ControlMsg) -> Option<Role> {
    match c {
        ControlMsg::Welcome { assigned_role, .. } => Some(*assigned_role),
        _ => None,
    }
}

fn revoked_reason(c: &ControlMsg) -> Option<String> {
    match c {
        ControlMsg::Revoked { reason } => Some(reason.clone()),
        _ => None,
    }
}

#[tokio::test]
async fn editing_the_invite_role_never_grants_more_than_the_link_was_minted_for() {
    let mut fx = host_fixture("rv-escalate").await;
    let view = fx.host.invite_link(Role::View);
    assert_eq!(view.role, Role::View);

    // The guest edits `?role=view` into `?role=edit` before joining.
    let tampered = InviteLink::parse(&view.to_url().replace("role=view", "role=edit")).unwrap();
    assert_eq!(tampered.role, Role::Edit, "the hint changed…");
    let g = join(blank(&mut fx), tampered, "mallory").await.unwrap();
    assert_eq!(g.role(), Role::View, "…but the grant still says view");
    let pid = g.peer_id();
    assert!(
        wait_until(Duration::from_secs(2), || fx.host.peers().iter().any(|p| p.peer_id == pid && p.role == Role::View))
            .await
    );

    // A comment grant asking for less gets less.
    let mut comment_asks_view = fx.host.invite_link(Role::Comment);
    comment_asks_view.role = Role::View;
    assert_eq!(join(blank(&mut fx), comment_asks_view, "carol").await.unwrap().role(), Role::View);

    // No grant, or a grant forged from the shared room key, is refused outright.
    let mut no_grant = fx.host.invite_link(Role::Edit);
    no_grant.grant.clear();
    let err = join(blank(&mut fx), no_grant, "eve").await.err().expect("refused");
    assert!(err.contains("invalid"), "{err}");
    let mut forged = fx.host.invite_link(Role::View);
    forged.grant = beryl_sync::GrantSecret::generate().unwrap().token("rv-escalate", "edit");
    forged.role = Role::Edit;
    assert!(join(blank(&mut fx), forged, "eve2").await.is_err());
}

#[tokio::test]
async fn one_hello_per_connection_and_peer_ids_are_bound_and_unique() {
    let fx = host_fixture("rv-hello").await;
    let view = fx.host.invite_link(Role::View);
    let edit = fx.host.invite_link(Role::Edit);

    // Admitted as View.
    let mut a = RawPeer::connect(&fx.host, "raw-a", &view).await;
    a.hello("raw-a", Role::Edit, &view.grant).await;
    assert_eq!(a.expect_control(welcome_role).await, Some(Role::View));

    // A second Hello on the same connection, now with an edit grant, changes nothing.
    a.hello("raw-a", Role::Edit, &edit.grant).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let roles: Vec<_> = fx.host.peers().into_iter().filter(|p| p.peer_id == "raw-a").map(|p| p.role).collect();
    assert_eq!(roles, vec![Role::View]);

    // A page edit from the view-only connection is dropped by the host.
    let before = fx.store_h.lock().unwrap().html(&fx.page_id, &fx.frame_id, false).unwrap();
    a.send(&WireMsg::PageSync {
        page_id: fx.page_id.clone(),
        payload: yrs::sync::SyncMessage::Update(vec![0, 0]).encode_v1(),
    })
    .await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(fx.store_h.lock().unwrap().html(&fx.page_id, &fx.frame_id, false).unwrap(), before);

    // Another connection claiming raw-a's id is refused (its packets get past the replay window
    // first, so the refusal is the duplicate-id check, not replay protection).
    let mut dup = RawPeer::connect(&fx.host, "raw-a", &edit).await;
    for _ in 0..20 {
        dup.cipher.seal(b"burn a sequence number").unwrap();
    }
    dup.hello("raw-a", Role::Edit, &edit.grant).await;
    let why = dup.expect_control(revoked_reason).await.expect("duplicate refused");
    assert!(why.contains("already in use"), "{why}");
    assert_eq!(fx.host.peers().iter().filter(|p| p.peer_id == "raw-a").count(), 1);
    assert_eq!(fx.host.peers().iter().find(|p| p.peer_id == "raw-a").unwrap().role, Role::View);

    // Claiming an id other than the packets' sender is refused, as is the host's own id.
    let mut spoof = RawPeer::connect(&fx.host, "raw-c", &edit).await;
    spoof.hello("someone-else", Role::Edit, &edit.grant).await;
    assert!(spoof.expect_control(revoked_reason).await.unwrap().contains("does not match"));
    let mut host_id = RawPeer::connect(&fx.host, "peer-host", &edit).await;
    for _ in 0..1000 {
        host_id.cipher.seal(b"x").unwrap();
    }
    host_id.hello("peer-host", Role::Edit, &edit.grant).await;
    assert!(host_id.expect_control(revoked_reason).await.unwrap().contains("already in use"));
}

#[tokio::test]
async fn a_guest_can_leave_and_rejoin_with_the_same_configured_id() {
    let mut fx = host_fixture("rv-rejoin").await;
    let invite = fx.host.invite_link(Role::Edit);

    let s1 = blank(&mut fx);
    let first = join(s1, invite.clone(), "alice").await.unwrap();
    let first_id = first.peer_id();
    drop(first);
    assert!(wait_until(Duration::from_secs(3), || !fx.host.peers().iter().any(|p| p.peer_id == first_id)).await);

    // Same configured id, same session of the app: admitted, and it syncs.
    let s2 = blank(&mut fx);
    let again = join(s2.clone(), invite, "alice").await.expect("rejoin admitted");
    assert_ne!(again.peer_id(), first_id);
    assert!(again.peer_id().starts_with("alice."));
    assert!(wait_until(Duration::from_secs(3), || s2.lock().unwrap().html(&fx.page_id, &fx.frame_id, false).is_ok()).await);
}

#[tokio::test]
async fn invites_after_a_revocation_carry_the_new_epoch_and_old_ones_stop_working() {
    let mut fx = host_fixture("rv-epoch").await;
    let old = fx.host.invite_link(Role::Edit);
    assert_eq!(old.epoch, 0);
    let sa = blank(&mut fx);
    let alice = join(sa.clone(), old.clone(), "alice").await.unwrap();
    let bob = join(blank(&mut fx), old.clone(), "bob").await.unwrap();

    assert_eq!(fx.host.revoke_peer(&bob.peer_id()).unwrap(), 1);
    let fresh = fx.host.invite_link(Role::Edit);
    assert_eq!(fresh.epoch, 1);
    assert!(fresh.to_url().contains("ep=1"));
    assert_ne!(fresh.room_key, old.room_key);

    // A newcomer with the new link joins, syncs, and edits reach the remaining guest.
    let sc = blank(&mut fx);
    let carol = join(sc.clone(), InviteLink::parse(&fresh.to_url()).unwrap(), "carol").await.expect("new link works");
    assert_eq!(carol.epoch(), 1);
    assert!(wait_until(Duration::from_secs(3), || sc.lock().unwrap().html(&fx.page_id, &fx.frame_id, false).is_ok()).await);
    assert!(wait_until(Duration::from_secs(3), || alice.epoch() == 1).await);
    insert_html(&sc, &fx.page_id, &fx.frame_id, "<p>From Carol after rotation</p>", "user:carol");
    assert!(
        wait_until(Duration::from_secs(4), || has_html(&sa, &fx.page_id, &fx.frame_id, "From Carol after rotation"))
            .await
    );

    // The pre-revocation link (what Bob still holds) no longer gets anyone in.
    assert!(join(blank(&mut fx), old, "bob-again").await.is_err());
}

#[tokio::test]
async fn updates_sealed_just_before_key_rotate_still_land_but_only_from_admitted_connections() {
    let mut fx = host_fixture("rv-grace").await;
    let edit = fx.host.invite_link(Role::Edit);

    // A raw Edit peer, admitted at epoch 0, that will not read KeyRotate.
    let mut raw = RawPeer::connect(&fx.host, "raw-slow", &edit).await;
    raw.hello("raw-slow", Role::Edit, &edit.grant).await;
    assert_eq!(raw.expect_control(welcome_role).await, Some(Role::Edit));

    // Build a genuine page update on a replica of the host's page.
    let replica = blank(&mut fx);
    let update = {
        let (pdiff, page_diff) = {
            let mut h = fx.store_h.lock().unwrap();
            let pd = h.project_diff(&yrs::StateVector::default());
            (pd, h.page_diff(&fx.page_id, &yrs::StateVector::default()).unwrap())
        };
        let mut r = replica.lock().unwrap();
        r.apply_remote_project(&pdiff, "peer-host").unwrap();
        r.apply_remote(&fx.page_id, &page_diff, "peer-host").unwrap();
        let captured: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
        let c2 = captured.clone();
        let page = fx.page_id.clone();
        r.add_sync_sink(Box::new(move |doc, _origin, u| {
            if doc == page {
                c2.lock().unwrap().push(u.to_vec());
            }
            true
        }));
        drop(r);
        insert_html(&replica, &fx.page_id, &fx.frame_id, "<p>In flight during rotation</p>", "user:slow");
        let list = captured.lock().unwrap().clone();
        assert!(!list.is_empty());
        list
    };

    // Revoke someone else: the host moves to epoch 1 while raw-slow still seals under epoch 0.
    let bob = join(blank(&mut fx), edit.clone(), "bob").await.unwrap();
    fx.host.revoke_peer(&bob.peer_id()).unwrap();
    assert_eq!(fx.host.epoch(), 1);

    for u in update {
        raw.send(&WireMsg::PageSync {
            page_id: fx.page_id.clone(),
            payload: yrs::sync::SyncMessage::Update(u).encode_v1(),
        })
        .await;
    }
    assert!(
        wait_until(Duration::from_secs(3), || has_html(&fx.store_h, &fx.page_id, &fx.frame_id, "In flight during rotation"))
            .await,
        "previous-epoch update from an admitted peer is applied during the grace window"
    );

    // But a brand-new connection cannot use the old epoch to get admitted.
    let mut late = RawPeer::connect(&fx.host, "raw-late", &edit).await;
    late.hello("raw-late", Role::Edit, &edit.grant).await;
    assert!(late.expect_control(welcome_role).await.is_none(), "old-epoch Hello is ignored");
}
