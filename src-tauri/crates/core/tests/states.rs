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
