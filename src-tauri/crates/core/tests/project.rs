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
