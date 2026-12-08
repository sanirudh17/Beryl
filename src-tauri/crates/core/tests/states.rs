// SPDX-License-Identifier: AGPL-3.0-only
//! States of a screen (D-163): the first state wraps the frame's content as `default`, a new state
//! copies the shown one, and showing one hides the rest; agents read them as links.

use beryl_core::html::SerializeOpts;
use beryl_core::model::FrameBox;
use beryl_core::ops::{OpsRequest, Op, Position};
use beryl_core::project::Project;

const USER: &str = "user:local";

#[test]
fn states_wrap_copy_and_switch() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "States").unwrap();
    let page = p.pages()[0].id.clone();
    let f = p.create_frame(&page, USER, Some("Inbox"), FrameBox { x: 0.0, y: 0.0, w: 390.0, h: 600.0 }).unwrap();
    p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::InsertHtml { parent: f.clone(), html: "<h1>Inbox</h1><ul><li>One</li></ul>".into(), position: Position::Last }], mutation_id: None }, USER).unwrap();

    let empty = p.add_state(&page, &f, "Empty", "agent:a/turn:1").unwrap();
    let states = p.screen_states(&page, &f).unwrap();
    let names: Vec<(&str, bool)> = states.iter().map(|(_, n, s)| (n.as_str(), *s)).collect();
    assert_eq!(names, vec![("default", false), ("empty", true)]);
    assert_eq!(states[1].0, empty);
    // The copy holds the same content; the frame keeps one child per state.
    let html = p.page(&page).unwrap().html(&f, SerializeOpts { meta: true });
    assert_eq!(html.matches("<h1").count(), 2, "{html}");
    assert!(html.contains("data-b-screen-state=\"empty\""));
    assert_eq!(p.page(&page).unwrap().child_ids(Some(&f)).len(), 2);

    p.show_state(&page, &f, "default", USER).unwrap();
    let shown: Vec<bool> = p.screen_states(&page, &f).unwrap().iter().map(|s| s.2).collect();
    assert_eq!(shown, vec![true, false]);
    assert!(p.add_state(&page, &f, "empty", USER).is_err());
    assert!(p.show_state(&page, &f, "loading", USER).is_err());
}

#[test]
fn comments_number_revert_some_and_past_frames() {
    use beryl_core::review::{Anchor, Comment};
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Review").unwrap();
    let page = p.pages()[0].id.clone();
    let f = p.create_frame(&page, USER, Some("F"), FrameBox { x: 0.0, y: 0.0, w: 300.0, h: 200.0 }).unwrap();
    p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::InsertHtml { parent: f.clone(), html: "<h1>One</h1><p>Two</p>".into(), position: Position::Last }], mutation_id: None }, USER).unwrap();
    let kids = p.page(&page).unwrap().child_ids(Some(&f));
    let (h1, para) = (kids[0].clone(), kids[1].clone());

    let c = |id: &str| Comment { id: id.into(), page: page.clone(), anchor: Anchor { kind: "node".into(), frame: f.clone(), node: Some(h1.clone()), ..Default::default() }, kind: "comment".into(), text: "Bigger".into(), author: USER.into(), status: "open".into(), ..Default::default() };
    assert_eq!(p.put_comment(c("a"), USER).unwrap().number, 1);
    assert_eq!(p.put_comment(c("b"), USER).unwrap().number, 2);
    // Updating keeps the number.
    assert_eq!(p.put_comment(Comment { status: "resolved".into(), ..c("a") }, USER).unwrap().number, 1);
    assert_eq!(p.comments().len(), 2);
    // A hand-off note travels into DESIGN.md.
    p.put_comment(Comment { handoff: true, text: "Headline stays one line".into(), ..c("b") }, USER).unwrap();
    assert!(p.design_md().contains("## Hand-off notes\n\n- Headline stays one line"));

    // An agent turn changes both layers; rejecting one change keeps the other.
    let before = p.checkpoint(&page, "turn", None, Some("user:local/turn:t1")).unwrap();
    p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![
        Op::SetStyles { id: h1.clone(), styles: beryl_core::ops::Entries(vec![("color".into(), Some("red".into()))]) },
        Op::SetStyles { id: para.clone(), styles: beryl_core::ops::Entries(vec![("color".into(), Some("blue".into()))]) },
    ], mutation_id: None }, "agent:a/turn:t1").unwrap();
    let after = p.checkpoint(&page, "turn", None, Some("user:local/turn:t1")).unwrap();
    p.revert_some(&before.id, &after.id, std::slice::from_ref(&h1)).unwrap();
    let pg = p.page(&page).unwrap();
    assert!(!pg.node(&h1).unwrap().style.iter().any(|(k, _)| k == "color"));
    assert!(pg.node(&para).unwrap().style.iter().any(|(k, v)| k == "color" && v == "blue"));

    // The frame as it was before the turn.
    let (html, b) = p.frame_html_at(&before.id, &f).unwrap().unwrap();
    assert!(html.contains("One") && !html.contains("blue") && !html.contains("red"), "{html}");
    assert_eq!(b.w, 300.0);
}
