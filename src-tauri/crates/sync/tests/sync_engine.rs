// SPDX-License-Identifier: AGPL-3.0-only
//! Integration & property tests for Milestones 1 & 2 of Step 9b (multiplayer sync engine +
//! XChaCha20-Poly1305 encryption, permissions, cross-peer claims, task merge race, and undo).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use beryl_core::history::is_well_formed;
use beryl_core::model::{FrameBox, Kind};
use beryl_core::ops::{Entries, Op, OpsRequest, Position};
use beryl_core::project::Project;
use beryl_core::tasks::{self, Task, TaskStatus};
use beryl_sync::{
    DropReason, InviteLink, Outbound, PeerInfo, Role, RoomCipher, RoomKey, SyncEngine, WireMsg,
};
use proptest::prelude::*;
use tempfile::tempdir;

type Outbox = Arc<Mutex<VecDeque<(String, String, Vec<u8>)>>>;

struct Node {
    peer_id: String,
    project: Project,
    engine: SyncEngine,
    cipher: RoomCipher,
    outbox: Outbox,
}

impl Node {
    fn new(
        peer_id: &str,
        role: Role,
        mut project: Project,
        key: &RoomKey,
    ) -> Self {
        let outbox: Outbox = Arc::default();
        let q = outbox.clone();
        project.add_sync_sink(Box::new(move |doc_id, origin, update| {
            q.lock()
                .expect("outbox")
                .push_back((doc_id.to_owned(), origin.to_owned(), update.to_vec()));
            true
        }));
        Self {
            peer_id: peer_id.to_owned(),
            project,
            engine: SyncEngine::new(peer_id, role),
            cipher: RoomCipher::new(peer_id, key, 0).unwrap(),
            outbox,
        }
    }

    fn drain_local(&mut self) -> Vec<Outbound> {
        let mut msgs = Vec::new();
        while let Some((doc_id, origin, update)) = self.outbox.lock().expect("outbox").pop_front() {
            if let Some(ob) = self.engine.on_local_update(&doc_id, &origin, &update) {
                msgs.push(ob);
            }
        }
        msgs
    }
}

/// Delivers all encrypted wire messages between `a` and `b` until both queues are quiescent.
fn pump_pair_with(a: &mut Node, b: &mut Node, seed_a: Vec<Outbound>, seed_b: Vec<Outbound>) {
    let mut to_b: VecDeque<Vec<u8>> = VecDeque::new();
    let mut to_a: VecDeque<Vec<u8>> = VecDeque::new();

    for ob in seed_a.into_iter().chain(a.drain_local()) {
        to_b.push_back(a.cipher.seal(&ob.msg.encode().unwrap()).unwrap());
    }
    for ob in seed_b.into_iter().chain(b.drain_local()) {
        to_a.push_back(b.cipher.seal(&ob.msg.encode().unwrap()).unwrap());
    }

    for _ in 0..64 {
        let mut progressed = false;
        while let Some(pkt) = to_b.pop_front() {
            progressed = true;
            let (sender, plain) = b.cipher.open(&pkt).unwrap();
            let msg = WireMsg::decode(&plain).unwrap();
            let h = b.engine.handle(&mut b.project, &sender, msg).unwrap();
            for ob in h.outbound {
                if ob.to.as_deref().is_none_or(|t| t == a.peer_id)
                    && ob.skip.as_deref() != Some(a.peer_id.as_str())
                {
                    to_a.push_back(b.cipher.seal(&ob.msg.encode().unwrap()).unwrap());
                }
            }
            for ob in b.drain_local() {
                to_a.push_back(b.cipher.seal(&ob.msg.encode().unwrap()).unwrap());
            }
        }
        while let Some(pkt) = to_a.pop_front() {
            progressed = true;
            let (sender, plain) = a.cipher.open(&pkt).unwrap();
            let msg = WireMsg::decode(&plain).unwrap();
            let h = a.engine.handle(&mut a.project, &sender, msg).unwrap();
            for ob in h.outbound {
                if ob.to.as_deref().is_none_or(|t| t == b.peer_id)
                    && ob.skip.as_deref() != Some(b.peer_id.as_str())
                {
                    to_b.push_back(a.cipher.seal(&ob.msg.encode().unwrap()).unwrap());
                }
            }
            for ob in a.drain_local() {
                to_b.push_back(a.cipher.seal(&ob.msg.encode().unwrap()).unwrap());
            }
        }
        if !progressed {
            break;
        }
    }
}

fn pump_pair(a: &mut Node, b: &mut Node) {
    pump_pair_with(a, b, Vec::new(), Vec::new());
}

fn handshake_pair(host: &mut Node, guest: &mut Node, guest_role: Role) {
    host.engine.add_peer(PeerInfo {
        peer_id: guest.peer_id.clone(),
        name: "Guest".into(),
        colour: "#0ca678".into(),
        role: guest_role,
        online: true,
    });
    guest.engine.add_peer(PeerInfo {
        peer_id: host.peer_id.clone(),
        name: "Host".into(),
        colour: "#2068cb".into(),
        role: Role::Host,
        online: true,
    });

    let init_h = host.engine.handshake_start(&mut host.project, &guest.peer_id).unwrap();
    let init_g = guest.engine.handshake_start(&mut guest.project, &host.peer_id).unwrap();
    pump_pair_with(host, guest, init_h, init_g);
}

#[test]
fn encrypted_handshake_live_edits_and_restart_persistence() {
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    let key = RoomKey::generate().unwrap();

    let mut proj_a = Project::create(dir_a.path(), "Shared").unwrap();
    let page_id = proj_a.pages()[0].id.clone();
    let frame_id = proj_a
        .create_frame(
            &page_id,
            "user:alice",
            Some("Hero"),
            FrameBox { x: 0.0, y: 0.0, w: 1200.0, h: 800.0 },
        )
        .unwrap();
    proj_a
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<h1 data-b-name=\"Title\">Hello world</h1>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:alice",
        )
        .unwrap();

    let proj_b = Project::create_blank(dir_b.path(), "Shared", &proj_a.info().id).unwrap();
    let mut host = Node::new("peer-alice", Role::Host, proj_a, &key);
    let mut guest = Node::new("peer-bob", Role::Edit, proj_b, &key);

    handshake_pair(&mut host, &mut guest, Role::Edit);
    assert_eq!(guest.project.pages().len(), 1);
    assert_eq!(guest.project.pages()[0].id, page_id);
    assert_eq!(
        host.project.html(&page_id, &frame_id, true).unwrap(),
        guest.project.html(&page_id, &frame_id, true).unwrap()
    );

    // Concurrent edits on both peers.
    host.project
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p data-b-name=\"FromHost\">Host line</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:alice",
        )
        .unwrap();
    guest
        .project
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p data-b-name=\"FromGuest\">Guest line</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:bob",
        )
        .unwrap();

    pump_pair(&mut host, &mut guest);
    let html_a = host.project.html(&page_id, &frame_id, true).unwrap();
    let html_b = guest.project.html(&page_id, &frame_id, true).unwrap();
    assert_eq!(html_a, html_b);
    assert!(html_a.contains("Host line") && html_a.contains("Guest line"));

    // Survive restart (reopen both from SQLite).
    let path_a = host.project.dir.clone();
    let path_b = guest.project.dir.clone();
    drop(host);
    drop(guest);
    let mut reopened_a = Project::open(&path_a).unwrap();
    let mut reopened_b = Project::open(&path_b).unwrap();
    assert_eq!(
        reopened_a.html(&page_id, &frame_id, true).unwrap(),
        html_a
    );
    assert_eq!(
        reopened_b.html(&page_id, &frame_id, true).unwrap(),
        html_a
    );
}

#[test]
fn claims_are_respected_across_peers_and_user_edits_win() {
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    let key = RoomKey::generate().unwrap();

    let mut proj_a = Project::create(dir_a.path(), "Claims").unwrap();
    let page_id = proj_a.pages()[0].id.clone();
    let frame_id = proj_a
        .create_frame(
            &page_id,
            "user:alice",
            Some("Card"),
            FrameBox { x: 0.0, y: 0.0, w: 600.0, h: 400.0 },
        )
        .unwrap();
    let res = proj_a
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p data-b-name=\"Copy\">Initial</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:alice",
        )
        .unwrap();
    let copy_id = res.created[0].clone();

    let proj_b = Project::create_blank(dir_b.path(), "Claims", &proj_a.info().id).unwrap();
    let mut host = Node::new("peer-alice", Role::Host, proj_a, &key);
    let mut guest = Node::new("peer-bob", Role::Edit, proj_b, &key);
    handshake_pair(&mut host, &mut guest, Role::Edit);

    // Alice's agent claims `copy_id`.
    host.project
        .claim(std::slice::from_ref(&copy_id), "agent:claude-alice", 60_000)
        .unwrap();
    pump_pair(&mut host, &mut guest);
    assert_eq!(
        guest.project.claim_of(&copy_id).map(|c| c.owner),
        Some("agent:claude-alice".to_owned())
    );

    // Bob's agent tries to edit `copy_id` -> REFUSED!
    let agent_err = guest.project.apply_ops(
        &page_id,
        &OpsRequest {
            frame: frame_id.clone(),
            rev: None,
            ops: vec![Op::SetText {
                id: copy_id.clone(),
                text: Some("Agent overwrite".into()),
                runs: None,
            }],
            mutation_id: None,
        },
        "agent:codex-bob",
    );
    assert!(agent_err.is_err(), "peer B's agent must be blocked by peer A's agent claim");

    // Bob as a human user edits `copy_id` -> USER EDITS WIN!
    guest
        .project
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::SetText {
                    id: copy_id.clone(),
                    text: Some("Human wins".into()),
                    runs: None,
                }],
                mutation_id: None,
            },
            "user:bob",
        )
        .unwrap();
    pump_pair(&mut host, &mut guest);
    assert!(host.project.html(&page_id, &copy_id, false).unwrap().contains("Human wins"));
}

#[test]
fn task_board_merge_race_yields_single_consistent_winner() {
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    let key = RoomKey::generate().unwrap();

    let mut proj_a = Project::create(dir_a.path(), "BoardRace").unwrap();
    let page_id = proj_a.pages()[0].id.clone();
    proj_a
        .put_task(
            Task {
                id: "t-race".into(),
                title: "Pricing card".into(),
                brief: String::new(),
                status: TaskStatus::Queued,
                page: Some(page_id),
                agent: None,
                role: Some("Designer".into()),
                group: None,
                assignee: None,
                owner: Some("Alice".into()),
                owner_peer: None,
                runner: None,
                slot: None,
                result: vec![],
                note: None,
                attempts: 0,
                created: 100,
                updated: 100,
            },
            "user:alice",
        )
        .unwrap();

    let proj_b = Project::create_blank(dir_b.path(), "BoardRace", &proj_a.info().id).unwrap();
    let mut host = Node::new("peer-alice", Role::Host, proj_a, &key);
    let mut guest = Node::new("peer-bob", Role::Edit, proj_b, &key);
    handshake_pair(&mut host, &mut guest, Role::Edit);

    // Concurrent claims on both peers before syncing!
    host.project
        .move_task("t-race", "agent:claude-alice", |t, now| {
            tasks::claim(t, "agent:claude-alice", now)
        })
        .unwrap();
    guest
        .project
        .move_task("t-race", "agent:codex-bob", |t, now| {
            tasks::claim(t, "agent:codex-bob", now)
        })
        .unwrap();

    pump_pair(&mut host, &mut guest);
    let ta = host.project.task("t-race").unwrap();
    let tb = guest.project.task("t-race").unwrap();
    // Both peers converge to the exact same single winner.
    assert_eq!(ta, tb);
    assert_eq!(ta.status, TaskStatus::Running);
    let winner = ta.assignee.clone().unwrap();
    let loser = if winner == "agent:claude-alice" {
        "agent:codex-bob"
    } else {
        "agent:claude-alice"
    };
    // The losing peer cannot complete the card under its own origin.
    assert!(
        host.project
            .move_task("t-race", loser, |t, now| {
                tasks::complete(t, loser, vec![], None, false, now)
            })
            .is_err()
    );
    // The winner can complete it.
    assert!(
        host.project
            .move_task("t-race", &winner, |t, now| {
                tasks::complete(t, &winner, vec!["f1".into()], Some("Done".into()), false, now)
            })
            .is_ok()
    );
}

#[test]
fn per_author_undo_never_undoes_remote_peer_steps() {
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    let key = RoomKey::generate().unwrap();

    let mut proj_a = Project::create(dir_a.path(), "UndoRoom").unwrap();
    let page_id = proj_a.pages()[0].id.clone();
    let frame_id = proj_a
        .create_frame(
            &page_id,
            "user:alice",
            Some("F"),
            FrameBox { x: 0.0, y: 0.0, w: 600.0, h: 400.0 },
        )
        .unwrap();
    proj_a.page(&page_id).unwrap().stop_capturing("user:alice");
    let proj_b = Project::create_blank(dir_b.path(), "UndoRoom", &proj_a.info().id).unwrap();
    let mut host = Node::new("peer-alice", Role::Host, proj_a, &key);
    let mut guest = Node::new("peer-bob", Role::Edit, proj_b, &key);
    handshake_pair(&mut host, &mut guest, Role::Edit);

    // Alice adds a local node; Bob adds a remote node.
    host.project
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p>Alice local</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:alice",
        )
        .unwrap();
    guest
        .project
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p>Bob remote</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:bob",
        )
        .unwrap();
    pump_pair(&mut host, &mut guest);

    // Alice presses Ctrl+Z (`undo_latest`): undoes Alice's step, NEVER Bob's!
    assert!(host.project.undo_latest(&page_id, "user:alice").unwrap());
    pump_pair(&mut host, &mut guest);
    let html_a = host.project.html(&page_id, &frame_id, false).unwrap();
    let html_b = guest.project.html(&page_id, &frame_id, false).unwrap();
    assert_eq!(html_a, html_b);
    assert!(!html_a.contains("Alice local"), "Alice's own step was undone");
    assert!(html_a.contains("Bob remote"), "Bob's remote step must survive Alice's undo");
}

#[test]
fn host_enforces_view_and_comment_permissions() {
    let dir_h = tempdir().unwrap();
    let dir_v = tempdir().unwrap();
    let dir_c = tempdir().unwrap();
    let key = RoomKey::generate().unwrap();

    let mut proj_h = Project::create(dir_h.path(), "Perms").unwrap();
    let page_id = proj_h.pages()[0].id.clone();
    let frame_id = proj_h
        .create_frame(
            &page_id,
            "user:host",
            Some("F"),
            FrameBox { x: 0.0, y: 0.0, w: 600.0, h: 400.0 },
        )
        .unwrap();

    let proj_v = Project::create_blank(dir_v.path(), "Perms", &proj_h.info().id).unwrap();
    let proj_c = Project::create_blank(dir_c.path(), "Perms", &proj_h.info().id).unwrap();

    let mut host = Node::new("peer-host", Role::Host, proj_h, &key);
    let mut viewer = Node::new("peer-view", Role::View, proj_v, &key);
    let mut commenter = Node::new("peer-comment", Role::Comment, proj_c, &key);

    handshake_pair(&mut host, &mut viewer, Role::View);
    handshake_pair(&mut host, &mut commenter, Role::Comment);

    // 1. A malicious View peer crafts a direct PageSync update -> host MUST drop it!
    viewer
        .project
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p>Sneaky viewer</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:viewer",
        )
        .unwrap();
    let sv_h = host.project.page_state_vector(&page_id).unwrap();
    let forged_page_update = viewer.project.page_diff(&page_id, &sv_h).unwrap();
    let handled = host
        .engine
        .handle(
            &mut host.project,
            "peer-view",
            WireMsg::PageSync {
                page_id: page_id.clone(),
                payload: yrs::updates::encoder::Encode::encode_v1(
                    &yrs::sync::SyncMessage::Update(forged_page_update),
                ),
            },
        )
        .unwrap();
    assert_eq!(handled.dropped, Some(DropReason::ViewOnlyCannotWrite));
    assert!(!host.project.html(&page_id, &frame_id, false).unwrap().contains("Sneaky viewer"));

    // 2. A Comment peer cannot mutate page nodes -> dropped!
    commenter
        .project
        .apply_ops(
            &page_id,
            &OpsRequest {
                frame: frame_id.clone(),
                rev: None,
                ops: vec![Op::InsertHtml {
                    parent: frame_id.clone(),
                    html: "<p>Sneaky commenter</p>".into(),
                    position: Position::Last,
                }],
                mutation_id: None,
            },
            "user:commenter",
        )
        .unwrap();
    let forged_commenter_page = commenter.project.page_diff(&page_id, &sv_h).unwrap();
    let h2 = host
        .engine
        .handle(
            &mut host.project,
            "peer-comment",
            WireMsg::PageSync {
                page_id: page_id.clone(),
                payload: yrs::updates::encoder::Encode::encode_v1(
                    &yrs::sync::SyncMessage::Update(forged_commenter_page),
                ),
            },
        )
        .unwrap();
    assert_eq!(h2.dropped, Some(DropReason::CommentOnlyCannotEditNodes));

    // 3. A Comment peer writing ONLY to `comments` map -> ACCEPTED!
    let proj_sv_h = host.project.project_state_vector();
    commenter
        .project
        .put_comment(
            beryl_core::review::Comment {
                id: "c1".into(),
                page: "p".into(),
                anchor: beryl_core::review::Anchor { kind: "point".into(), frame: "f".into(), ..Default::default() },
                kind: "comment".into(),
                text: "Tighten padding".into(),
                author: "user:commenter".into(),
                status: "open".into(),
                ..Default::default()
            },
            "user:commenter",
        )
        .unwrap();
    let comment_diff = commenter.project.project_diff(&proj_sv_h);
    let h3 = host
        .engine
        .handle(
            &mut host.project,
            "peer-comment",
            WireMsg::ProjectSync(yrs::updates::encoder::Encode::encode_v1(
                &yrs::sync::SyncMessage::Update(comment_diff),
            )),
        )
        .unwrap();
    assert_eq!(h3.dropped, None);
    assert!(h3.project_maps_changed.contains(&"comments".to_owned()));
    assert_eq!(host.project.comments().len(), 1);

    // 4. A Comment peer trying to add a page (modifying `pages` map) -> DROPPED!
    let proj_sv_h2 = host.project.project_state_vector();
    commenter.project.create_page("Forbidden Page").unwrap();
    let page_add_diff = commenter.project.project_diff(&proj_sv_h2);
    let h4 = host
        .engine
        .handle(
            &mut host.project,
            "peer-comment",
            WireMsg::ProjectSync(yrs::updates::encoder::Encode::encode_v1(
                &yrs::sync::SyncMessage::Update(page_add_diff),
            )),
        )
        .unwrap();
    assert_eq!(h4.dropped, Some(DropReason::CommentOnlyCannotModifyProjectMap));
    assert_eq!(host.project.pages().len(), 1);
}

#[test]
fn invite_link_keeps_key_strictly_in_fragment() {
    let key = RoomKey::generate().unwrap();
    let link = InviteLink {
        room_id: "rm_a1b2c3d4".into(),
        role: Role::Edit,
        lan_addr: Some("192.168.1.42:49200".into()),
        relay_url: Some("wss://relay.example.com/ws".into()),
        allow_save_copy: true,
        room_key: key.to_base64url(),
        epoch: 3,
        grant: "g-token_AbC".into(),
    };
    let url = link.to_url();
    let (before_hash, after_hash) = url.split_once('#').expect("fragment");
    assert!(!before_hash.contains(&link.room_key), "key must never appear before #");
    assert!(!before_hash.contains(&link.grant), "grant must never appear before #");
    assert!(after_hash.contains(&format!("key={}", link.room_key)));
    assert!(after_hash.contains("ep=3") && after_hash.contains("grant=g-token_AbC"));
    assert_eq!(InviteLink::parse(&url).unwrap(), link);
    // Epoch 0 and no grant keep the short form, and still parse.
    let plain = InviteLink { epoch: 0, grant: String::new(), ..link.clone() };
    assert!(!plain.to_url().contains("ep="));
    assert_eq!(InviteLink::parse(&plain.to_url()).unwrap(), plain);
}

// ---------- Property test: concurrent random ops across synced Projects converge ----------

const SNIPPETS: &[&str] = &[
    "<div class=\"flex gap-2 p-4\"><p>Hello <strong>world</strong></p><span>tag</span></div>",
    "<section><h2>Title</h2><ul><li>One</li><li>Two</li></ul></section>",
    "<button class=\"rounded-lg px-3 py-1\">Buy</button>",
    "<div><div><p>Nested</p></div></div>",
];

#[derive(Debug, Clone)]
struct Step(u8, u16, u16, u8);

fn steps() -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec(
        (0u8..8, any::<u16>(), any::<u16>(), any::<u8>()).prop_map(|(a, b, c, d)| Step(a, b, c, d)),
        1..12,
    )
}

fn apply_random_steps(proj: &mut Project, page_id: &str, frame_id: &str, steps: &[Step], origin: &str) {
    for s in steps {
        let (nodes, conts, texts) = {
            let p = proj.page(page_id).unwrap();
            let mut nodes = p.subtree(frame_id);
            nodes.retain(|id| id != frame_id);
            let mut conts: Vec<String> = p
                .subtree(frame_id)
                .into_iter()
                .filter(|id| {
                    p.kind(id).is_some_and(|k| k == Kind::El || k == Kind::Frame)
                        && !matches!(p.tag(id), Some("img" | "br" | "hr" | "input"))
                })
                .collect();
            conts.sort();
            let texts: Vec<String> = nodes
                .iter()
                .filter(|id| p.kind(id) == Some(Kind::Text))
                .cloned()
                .collect();
            (nodes, conts, texts)
        };
        let pick = |v: &[String], i: u16| (!v.is_empty()).then(|| v[i as usize % v.len()].clone());
        let op = match s.0 {
            0 | 1 => pick(&conts, s.1).map(|parent| Op::InsertHtml {
                parent,
                html: SNIPPETS[s.3 as usize % SNIPPETS.len()].into(),
                position: if s.2.is_multiple_of(2) {
                    Position::First
                } else {
                    Position::Last
                },
            }),
            2 => pick(&nodes, s.1).map(|id| Op::SetStyles {
                id,
                styles: Entries(vec![("color".into(), Some("#111111".into()))]),
            }),
            3 => pick(&texts, s.1).map(|id| Op::SetText {
                id,
                text: Some(format!("t{}", s.2)),
                runs: None,
            }),
            4 => pick(&nodes, s.1).map(|id| Op::Move {
                id,
                position: if s.3.is_multiple_of(2) {
                    Position::First
                } else {
                    Position::Last
                },
            }),
            5 => pick(&nodes, s.1).and_then(|id| {
                pick(&conts, s.2).map(|parent| Op::Reparent {
                    id,
                    parent,
                    position: Position::Index(s.3 as u32 % 3),
                })
            }),
            6 => pick(&nodes, s.1).map(|id| Op::Delete { ids: vec![id] }),
            _ => pick(&nodes, s.1).map(|id| Op::Rename {
                id,
                name: Some(format!("L{}", s.2)),
            }),
        };
        if let Some(op) = op {
            let _ = proj.apply_ops(
                page_id,
                &OpsRequest {
                    frame: frame_id.into(),
                    rev: None,
                    ops: vec![op],
                    mutation_id: None,
                },
                origin,
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, .. ProptestConfig::default() })]

    #[test]
    fn two_projects_over_encrypted_sync_engine_converge_without_cycles_or_orphans(
        setup in steps(),
        a_steps in steps(),
        b_steps in steps(),
    ) {
        let dir_a = tempdir().unwrap();
        let dir_b = tempdir().unwrap();
        let key = RoomKey::generate().unwrap();

        let mut proj_a = Project::create(dir_a.path(), "Prop").unwrap();
        let page_id = proj_a.pages()[0].id.clone();
        let frame_id = proj_a
            .create_frame(&page_id, "user:a", Some("F"), FrameBox { x: 0.0, y: 0.0, w: 800.0, h: 600.0 })
            .unwrap();
        apply_random_steps(&mut proj_a, &page_id, &frame_id, &setup, "user:a");

        let proj_b = Project::create_blank(dir_b.path(), "Prop", &proj_a.info().id).unwrap();
        let mut host = Node::new("peer-a", Role::Host, proj_a, &key);
        let mut guest = Node::new("peer-b", Role::Edit, proj_b, &key);
        handshake_pair(&mut host, &mut guest, Role::Edit);

        // Concurrent edits on both Projects.
        apply_random_steps(&mut host.project, &page_id, &frame_id, &a_steps, "user:a");
        apply_random_steps(&mut guest.project, &page_id, &frame_id, &b_steps, "user:b");

        pump_pair(&mut host, &mut guest);
        // Second round ensures any system:repair transactions also propagate cleanly.
        pump_pair(&mut host, &mut guest);

        prop_assert!(is_well_formed(host.project.page(&page_id).unwrap()), "cycles/orphans on host");
        prop_assert!(is_well_formed(guest.project.page(&page_id).unwrap()), "cycles/orphans on guest");
        prop_assert_eq!(
            host.project.page(&page_id).unwrap().snapshot(),
            guest.project.page(&page_id).unwrap().snapshot()
        );
        prop_assert_eq!(
            host.project.html(&page_id, &frame_id, true).unwrap(),
            guest.project.html(&page_id, &frame_id, true).unwrap()
        );
    }
}
