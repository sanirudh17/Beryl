// SPDX-License-Identifier: AGPL-3.0-only
//! Projects on disk: create, write, reopen, history, checkpoints, broadcast, idempotency.

use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, Op, OpsRequest, Position};
use beryl_core::project::{DocPatch, Project, folder_name};
use std::sync::{Arc, Mutex};

const USER: &str = "user:local";

fn req(frame: &str, ops: Vec<Op>) -> OpsRequest {
    OpsRequest { frame: frame.into(), rev: None, ops, mutation_id: None }
}

#[test]
fn a_project_survives_reopening() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, page, frame, html) = {
        let mut p = Project::create(tmp.path(), "Acme: Site").unwrap();
        assert!(p.dir.ends_with("Acme- Site.beryl"));
        for f in ["project.json", "beryl.db", "assets", "exports"] {
            assert!(p.dir.join(f).exists(), "{f}");
        }
        let page = p.pages()[0].id.clone();
        let frame = p.create_frame(&page, USER, Some("Home"), FrameBox { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 }).unwrap();
        p.apply_ops(&page, &req(&frame, vec![Op::InsertHtml {
            parent: frame.clone(),
            html: r#"<header class="flex items-center gap-4 px-8"><h1 class="text-2xl font-semibold">Acme</h1><nav>Docs <strong>Blog</strong></nav></header>"#.into(),
            position: Position::Last,
        }]), "agent:s1/turn:1").unwrap();
        let html = p.html(&page, &frame, true).unwrap();
        (p.dir.clone(), page, frame, html)
    };
    let mut p = Project::open(&dir).unwrap();
    assert_eq!(p.info().name, "Acme: Site");
    assert_eq!(p.pages().len(), 1);
    assert_eq!(p.html(&page, &frame, true).unwrap(), html);
    assert!(p.log(&page, 10).unwrap().iter().any(|e| e.kind == "apply_ops" && e.author == "agent:s1"));
}

#[test]
fn checkpoints_restore_and_revert() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "P").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p.create_frame(&page, USER, None, FrameBox::default()).unwrap();
    let r = p.apply_ops(&page, &req(&frame, vec![Op::InsertHtml { parent: frame.clone(), html: "<div>a</div>".into(), position: Position::Last }]), USER).unwrap();
    let div = r.created[0].clone();
    let start = p.checkpoint(&page, "turn", Some("before"), Some("agent:s/turn:7")).unwrap();
    let base = p.html(&page, &frame, false).unwrap();
    p.apply_ops(&page, &req(&frame, vec![
        Op::SetStyles { id: div.clone(), styles: Entries::from([("color", Some("red"))]) },
        Op::InsertHtml { parent: frame.clone(), html: "<p>new</p>".into(), position: Position::Last },
    ]), "agent:s/turn:7").unwrap();
    let end = p.checkpoint(&page, "turn", Some("after"), Some("agent:s/turn:7")).unwrap();
    assert_eq!(end.turn_id.as_deref(), Some("7"));
    let changes = p.diff(&start.id, &end.id).unwrap();
    assert_eq!(changes.len(), 2);
    // Revert the turn: back to the base.
    p.revert(&start.id, &end.id).unwrap();
    assert_eq!(p.html(&page, &frame, false).unwrap(), base);
    // Restore to the end: forward again, as a new transaction.
    p.restore(&end.id).unwrap();
    assert!(p.html(&page, &frame, false).unwrap().contains("color: red"));
    // And it all survives a reopen.
    let dir = p.dir.clone();
    let after = p.html(&page, &frame, false).unwrap();
    drop(p);
    let mut p = Project::open(&dir).unwrap();
    assert_eq!(p.html(&page, &frame, false).unwrap(), after);
    assert_eq!(p.checkpoints(&page).unwrap().len(), 2);
}

#[test]
fn views_receive_node_patches_and_retries_are_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "P").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p.create_frame(&page, USER, None, FrameBox::default()).unwrap();
    let got: Arc<Mutex<Vec<DocPatch>>> = Arc::default();
    let g = got.clone();
    let (sub, initial) = p.subscribe(&page, Box::new(move |d| {
        g.lock().unwrap().push(d.clone());
        true
    })).unwrap();
    assert_eq!(initial.len(), 1);
    let mut r = req(&frame, vec![Op::InsertHtml { parent: frame.clone(), html: "<p>hi</p>".into(), position: Position::Last }]);
    r.mutation_id = Some("m-1".into());
    let first = p.apply_ops(&page, &r, "agent:s/turn:1").unwrap();
    let again = p.apply_ops(&page, &r, "agent:s/turn:1").unwrap();
    assert!(again.replayed);
    assert_eq!(again.created, first.created);
    assert_eq!(p.page(&page).unwrap().child_ids(Some(&frame)).len(), 1);
    let patches = got.lock().unwrap().clone();
    assert_eq!(patches.len(), 1, "the retry broadcasts nothing");
    assert_eq!(patches[0].put.len(), 1);
    assert_eq!(patches[0].put[0].id, first.created[0]);
    assert_eq!(patches[0].frames[0].frame, frame);
    // Undo is per author and is broadcast as a removal.
    assert!(p.undo(&page, "agent:s").unwrap());
    assert_eq!(got.lock().unwrap().last().unwrap().del, first.created);
    p.unsubscribe(sub);
}

#[test]
fn claims_block_other_agents() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "P").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p.create_frame(&page, USER, None, FrameBox::default()).unwrap();
    let r = p.apply_ops(&page, &req(&frame, vec![Op::InsertHtml { parent: frame.clone(), html: "<div><p>x</p></div>".into(), position: Position::Last }]), USER).unwrap();
    p.claim(std::slice::from_ref(&r.created[0]), "agent:a", 60_000).unwrap();
    let edit = req(&frame, vec![Op::SetText { id: r.created[1].clone(), text: Some("y".into()), runs: None }]);
    assert!(p.apply_ops(&page, &edit, "agent:b/turn:1").is_err());
    assert!(p.apply_ops(&page, &edit, "agent:a/turn:1").is_ok());
    p.release(std::slice::from_ref(&r.created[0]), "agent:a").unwrap();
    assert!(p.apply_ops(&page, &edit, "agent:b/turn:1").is_ok());
}

#[test]
fn tasks_and_claims_are_listed_and_survive_reopening() {
    use beryl_core::tasks::{self, Task, TaskStatus};
    let tmp = tempfile::tempdir().unwrap();
    let dir = {
        let mut p = Project::create(tmp.path(), "P").unwrap();
        let page = p.pages()[0].id.clone();
        let frame = p.create_frame(&page, USER, None, FrameBox::default()).unwrap();
        p.claim(std::slice::from_ref(&frame), "agent:a", 60_000).unwrap();
        assert_eq!(p.claims().iter().map(|c| (c.node.as_str(), c.owner.as_str())).collect::<Vec<_>>(), vec![(frame.as_str(), "agent:a")]);
        let t = Task {
            id: "t1".into(), title: "3 hero variants".into(), brief: String::new(), status: TaskStatus::Queued,
            page: Some(page), agent: None, role: Some("Designer".into()), group: None, assignee: None, owner: None, owner_peer: None, runner: None,
            slot: None, result: vec![], note: None, attempts: 0, created: 0, updated: 0,
        };
        assert!(p.put_task(Task { title: " ".into(), ..t.clone() }, USER).is_err());
        let saved = p.put_task(t, USER).unwrap();
        assert!(saved.created > 0);
        p.move_task("t1", "agent:a", |t, now| tasks::claim(t, "agent:a", now)).unwrap();
        assert!(p.move_task("t1", "agent:b", |t, now| tasks::claim(t, "agent:b", now)).is_err());
        assert!(p.move_task("nope", USER, |t, _| Ok(t)).is_err());
        p.dir.clone()
    };
    let mut p = Project::open(&dir).unwrap();
    let t = &p.tasks()[0];
    assert_eq!((t.status, t.assignee.as_deref()), (TaskStatus::Running, Some("agent:a")));
    assert_eq!(p.claims().len(), 1);
    p.remove_task("t1", USER).unwrap();
    assert!(p.tasks().is_empty());
}

#[test]
fn folder_names_are_safe() {
    assert_eq!(folder_name("a/b"), "a-b.beryl");
    assert_eq!(folder_name("  "), "Untitled.beryl");
}

#[test]
fn ctrl_z_undoes_the_latest_change_by_user_or_agent() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Undo").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p.create_frame(&page, USER, Some("F"), FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
    p.page(&page).unwrap().stop_capturing(USER);
    let add = |p: &mut Project, text: &str, who: &str| {
        let html = format!("<p>{text}</p>");
        p.apply_ops(&page, &req(&frame, vec![Op::InsertHtml { parent: frame.clone(), html, position: Position::Last }]), who).unwrap();
    };
    add(&mut p, "mine", USER);
    p.page(&page).unwrap().stop_capturing(USER);
    add(&mut p, "agent one", "agent:claude/turn:1");
    add(&mut p, "agent two", "agent:claude/turn:2");
    let html = |p: &mut Project| p.html(&page, &frame, false).unwrap();
    assert!(p.undo_latest(&page, USER).unwrap());
    assert!(html(&mut p).contains("agent one") && !html(&mut p).contains("agent two"));
    assert!(p.undo_latest(&page, USER).unwrap());
    assert!(!html(&mut p).contains("agent one") && html(&mut p).contains("mine"));
    assert!(p.undo_latest(&page, USER).unwrap());
    assert!(!html(&mut p).contains("mine"));
    assert!(p.redo_latest(&page).unwrap());
    assert!(html(&mut p).contains("mine") && !html(&mut p).contains("agent one"));
    assert!(p.redo_latest(&page).unwrap());
    assert!(html(&mut p).contains("agent one"));
}

#[test]
fn an_agent_can_ask_what_the_user_changed_since_it_last_looked() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Edits").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p.create_frame(&page, "agent:claude", Some("F"), FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
    let add = |p: &mut Project, text: &str, who: &str| {
        p.apply_ops(&page, &req(&frame, vec![Op::InsertHtml { parent: frame.clone(), html: format!("<p>{text}</p>"), position: Position::Last }]), who).unwrap();
        p.page(&page).unwrap().child_ids(Some(&frame)).pop().unwrap()
    };
    let theirs = add(&mut p, "agent", "agent:claude/turn:1");
    let (seen, edits) = p.user_edits(&page, 0);
    assert!(edits.is_empty(), "an agent's own work is not news");
    let mine = add(&mut p, "mine", USER);
    let (now, edits) = p.user_edits(&page, seen);
    assert!(edits.iter().any(|e| e.id == mine && e.frame.as_ref() == Some(&frame)) && !edits.iter().any(|e| e.id == theirs), "{edits:?}");
    assert!(p.user_edits(&page, now).1.is_empty(), "told once");
    // Taking back an agent's step is the user's doing too.
    p.apply_ops(&page, &req(&frame, vec![Op::Delete { ids: vec![mine] }]), "agent:claude/turn:2").unwrap();
    assert!(p.user_edits(&page, now).1.is_empty());
    assert!(p.undo_latest(&page, USER).unwrap());
    assert!(!p.user_edits(&page, now).1.is_empty());
}

#[test]
fn delete_page_keeps_at_least_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = beryl_core::project::Project::create(dir.path(), "Pages").unwrap();
    let first = p.pages()[0].id.clone();
    assert!(p.delete_page(&first).is_err(), "the last page stays");
    let second = p.create_page("Second").unwrap();
    p.delete_page(&first).unwrap();
    let left: Vec<String> = p.pages().into_iter().map(|i| i.id).collect();
    assert_eq!(left, vec![second.id]);
    assert!(p.delete_page("nope").is_err());
}

#[test]
fn fast_page_load_matches_legacy_update_replay() {
    use beryl_core::model;
    use beryl_core::page::Page;
    use beryl_core::store::Store;

    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "CompareLoad").unwrap();
    let page = p.pages()[0].id.clone();
    let f1 = p
        .create_frame(&page, USER, Some("Hero"), FrameBox { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 })
        .unwrap();
    let f2 = p
        .create_frame(&page, USER, Some("Card"), FrameBox { x: 1500.0, y: 0.0, w: 400.0, h: 600.0 })
        .unwrap();

    // Rich content: elements, inline marks, SVG, attrs, styles, reorders, deletes.
    let r1 = p
        .apply_ops(
            &page,
            &req(
                &f1,
                vec![Op::InsertHtml {
                    parent: f1.clone(),
                    html: r#"<section data-role="hero" style="display:flex;gap:16px"><h1>Title <strong>bold</strong></h1><svg viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg><p class="drop">bye</p></section>"#.into(),
                    position: Position::Last,
                }],
            ),
            "agent:a/turn:1",
        )
        .unwrap();
    let cp_mid = p.checkpoint(&page, "manual", Some("mid"), Some(USER)).unwrap();

    // Force a snapshot into the store at this point, then make tail updates after it.
    let mid_state = p.page(&page).unwrap().encode_state();
    let db_path = p.dir.join("beryl.db");
    {
        let store = Store::open(&db_path).unwrap();
        let seq = store.max_seq(&page).unwrap();
        store.put_snapshot(&page, seq, &mid_state).unwrap();
    }

    let drop_id = r1.created.last().unwrap().clone();
    p.apply_ops(
        &page,
        &req(
            &f1,
            vec![
                Op::Delete { ids: vec![drop_id] },
                Op::SetStyles { id: r1.created[0].clone(), styles: Entries::from([("padding", Some("24px"))]) },
            ],
        ),
        USER,
    )
    .unwrap();
    p.apply_ops(
        &page,
        &req(
            &f2,
            vec![Op::InsertHtml {
                parent: f2.clone(),
                html: r#"<div style="color:#111"><span>one</span><span>two</span></div>"#.into(),
                position: Position::Last,
            }],
        ),
        "agent:b/turn:2",
    )
    .unwrap();
    let cp_end = p.checkpoint(&page, "manual", Some("end"), Some(USER)).unwrap();
    let dir = p.dir.clone();
    drop(p);

    // Load the stored snapshot + tail updates BOTH ways and compare everything.
    let store = Store::open(&db_path).unwrap();
    let (after, snap) = store.snapshot(&page, None).unwrap().unwrap();
    let tail = store.updates(&page, after, None).unwrap();

    // Legacy way: observers attached before loading, one apply_update per update.
    let mut legacy = Page::with_client(&page, Some(42));
    legacy.apply_update(&snap, "system:load").unwrap();
    for (_, u) in &tail {
        legacy.apply_update(u, "system:load").unwrap();
    }
    legacy.take_pending();
    legacy.refresh();

    // New way: single transaction before observers + single-pass index.
    let tail_slices: Vec<&[u8]> = tail.iter().map(|(_, u)| u.as_slice()).collect();
    let mut fast = Page::load_updates(&page, Some(42), Some(&snap), &tail_slices).unwrap();

    assert!(fast.take_pending().is_empty(), "load must not queue pending updates");
    assert_eq!(fast.all_ids(), legacy.all_ids());
    assert_eq!(fast.frames(), legacy.frames());
    assert_eq!(fast.state_vector(), legacy.state_vector());
    assert_eq!(fast.child_orders(None), legacy.child_orders(None));
    for id in fast.all_ids() {
        assert_eq!(fast.node(&id), legacy.node(&id), "node {id}");
        assert_eq!(fast.child_orders(Some(&id)), legacy.child_orders(Some(&id)), "children of {id}");
        assert_eq!(fast.frame_of(&id), legacy.frame_of(&id), "frame_of {id}");
    }
    for f in fast.frames() {
        assert_eq!(fast.html(&f, Default::default()), legacy.html(&f, Default::default()));
        assert!(fast.rev(&f) >= 1);
    }
    // Single-pass read_all_nodes matches read_node for every id.
    let fast_all = {
        let txn = fast.read();
        model::read_all_nodes(&txn, fast.nodes())
    };
    let legacy_all: Vec<_> = legacy.all_ids().iter().filter_map(|id| legacy.node(id)).collect();
    assert_eq!(fast_all, legacy_all);

    // Post-load writes, revisions, pending updates, undo/redo all work identically.
    let before_rev = fast.rev(&f1);
    let (_, ch) = fast.write(USER, |txn, nodes| {
        let m = model::node_map(txn, nodes, &r1.created[0]).unwrap();
        model::set_style(txn, &m, "margin", Some("8px"));
    });
    assert_eq!(fast.rev(&f1), before_rev + 1);
    assert_eq!(fast.node_rev(&r1.created[0]), before_rev + 1);
    assert!(!ch.put.is_empty());
    assert_eq!(fast.take_pending().len(), 1);
    assert!(fast.undo(USER).is_some());
    assert!(!fast.node(&r1.created[0]).unwrap().style.iter().any(|(k, _)| k == "margin"));
    assert!(fast.redo(USER).is_some());
    assert!(fast.node(&r1.created[0]).unwrap().style.iter().any(|(k, _)| k == "margin"));

    // Checkpoints and diffs on the reopened project match too.
    let mut reopened = Project::open(&dir).unwrap();
    let diff = reopened.diff(&cp_mid.id, &cp_end.id).unwrap();
    assert!(!diff.is_empty());
    reopened.restore(&cp_mid.id).unwrap();
    assert!(reopened.html(&page, &f1, false).unwrap().contains("bye"));
    reopened.restore(&cp_end.id).unwrap();
    assert!(!reopened.html(&page, &f1, false).unwrap().contains("bye"));
}

#[test]
fn compact_state_shrinks_undo_bloat_and_syncs_cleanly() {
    use beryl_core::model::{self, Kind, NodeData};
    use beryl_core::page::Page;
    use yrs::Map;

    let mut host = Page::with_client("p", Some(1));
    let (f, _) = host.create_frame(USER, Some("F"), FrameBox::default());
    for i in 0..80 {
        let id = format!("n{i:06}");
        let mut n = NodeData::new(id.clone(), Kind::El, "div");
        n.parent = Some(f.clone());
        n.root = Some(f.clone());
        n.order = format!("a{i:04}");
        n.svg = Some("x".repeat(400));
        host.write("agent:a/turn:1", |txn, nodes| model::write_node(txn, nodes, &n));
        host.write("agent:a/turn:2", |txn, nodes| {
            nodes.remove(txn, &id);
        });
    }
    let raw = host.encode_state();
    let compact = Page::compact_state(&raw).unwrap();
    assert!(compact.len() * 4 < raw.len(), "expected compaction: raw={} compact={}", raw.len(), compact.len());

    // Loading compacted state vs raw state produces identical content and StateVector.
    let from_raw = Page::load_updates("p", Some(2), Some(&raw), &[]).unwrap();
    let from_compact = Page::load_updates("p", Some(3), Some(&compact), &[]).unwrap();
    assert_eq!(from_raw.state_vector(), from_compact.state_vector());
    assert_eq!(from_raw.all_ids(), from_compact.all_ids());
    assert_eq!(from_raw.snapshot(), from_compact.snapshot());

    // A loaded (skip_gc=true) page and a fresh (skip_gc=false) peer converge via yrs diffs.
    let mut loaded = from_raw;
    let mut peer = Page::with_client("p", Some(4));
    let diff_to_peer = loaded.encode_diff(&peer.state_vector());
    peer.apply_update(&diff_to_peer, "remote:host").unwrap();
    assert_eq!(peer.snapshot(), loaded.snapshot());
    let (f_peer, _) = peer.create_frame("user:peer", Some("PeerFrame"), FrameBox::default());
    let diff_to_loaded = peer.encode_diff(&loaded.state_vector());
    loaded.apply_update(&diff_to_loaded, "remote:peer").unwrap();
    assert!(loaded.exists(&f_peer));
    assert_eq!(peer.snapshot(), loaded.snapshot());
}

#[test]
fn legacy_snapshot_and_long_tail_compact_once_and_preserve_checkpoints() {
    use beryl_core::page::Page;
    use beryl_core::store::Store;

    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "LegacyCompact").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p
        .create_frame(&page, USER, Some("Main"), FrameBox { x: 0.0, y: 0.0, w: 800.0, h: 600.0 })
        .unwrap();

    // Create and delete layers to generate undo-pinned deleted blocks, then write a legacy snapshot.
    let kept = p
        .apply_ops(
            &page,
            &req(&frame, vec![Op::InsertHtml { parent: frame.clone(), html: "<p>keep</p>".into(), position: Position::Last }]),
            USER,
        )
        .unwrap()
        .created[0]
        .clone();
    let cp_before = p.checkpoint(&page, "manual", Some("before-churn"), Some(USER)).unwrap();

    for i in 0..30 {
        let r = p
            .apply_ops(
                &page,
                &req(&frame, vec![Op::InsertHtml { parent: frame.clone(), html: format!("<div>{}</div>", "x".repeat(200)), position: Position::Last }]),
                &format!("agent:a/turn:{i}"),
            )
            .unwrap();
        p.apply_ops(&page, &req(&frame, vec![Op::Delete { ids: r.created }]), &format!("agent:a/turn:d{i}"))
            .unwrap();
    }
    let legacy_raw = p.page(&page).unwrap().encode_state();
    let db_path = p.dir.join("beryl.db");
    {
        let store = Store::open(&db_path).unwrap();
        let seq = store.max_seq(&page).unwrap();
        store.put_snapshot(&page, seq, &legacy_raw).unwrap();
    }
    let dir = p.dir.clone();
    drop(p);

    // Reopen: legacy snapshot has no compact_seq meta, so compaction is requested.
    let mut p = Project::open(&dir).unwrap();
    let _ = p.page(&page).unwrap();
    assert!(p.page_needs_compaction(&page).unwrap());
    let (seq, raw) = p.snapshot_for_compaction(&page).unwrap().expect("should compact");
    let compacted = Page::compact_state(&raw).unwrap();
    assert!(compacted.len() * 2 < legacy_raw.len(), "expected shrinkage: {} -> {}", legacy_raw.len(), compacted.len());
    p.finish_compaction(&page, seq, &compacted).unwrap();

    // Idempotent: once marked compacted with no long tail, compaction is skipped.
    assert!(!p.page_needs_compaction(&page).unwrap());
    assert!(p.snapshot_for_compaction(&page).unwrap().is_none());

    // Earlier checkpoint still restores cleanly and live content is untouched.
    let live_html = p.html(&page, &frame, true).unwrap();
    assert!(live_html.contains("keep"));
    assert!(p.page(&page).unwrap().exists(&kept));
    let (_, snap_before) = p.snapshot_at(&cp_before.id).unwrap();
    assert!(snap_before.contains_key(&kept));

    // A long tail (>= 50 updates) after compaction triggers compaction again.
    for i in 0..beryl_core::project::COMPACT_TAIL_THRESHOLD {
        p.apply_ops(
            &page,
            &req(&frame, vec![Op::SetStyles { id: kept.clone(), styles: Entries(vec![("margin-top".into(), Some(format!("{i}px")))]) }]),
            USER,
        )
        .unwrap();
    }
    assert!(p.page_needs_compaction(&page).unwrap());
    let (seq2, raw2) = p.snapshot_for_compaction(&page).unwrap().expect("long tail should compact");
    let compacted2 = Page::compact_state(&raw2).unwrap();
    p.finish_compaction(&page, seq2, &compacted2).unwrap();
    assert!(!p.page_needs_compaction(&page).unwrap());
    let expected_html = p.html(&page, &frame, true).unwrap();
    drop(p);

    let mut reopened = Project::open(&dir).unwrap();
    assert_eq!(reopened.html(&page, &frame, true).unwrap(), expected_html);
}
