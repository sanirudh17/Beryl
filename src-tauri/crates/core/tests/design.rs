// SPDX-License-Identifier: AGPL-3.0-only
//! The design system in a project (step 10, D-156): tokens, screens, themes and frame links.

use beryl_core::design::{Screen, Token, TokenKind, TypeStyle};
use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, Op, OpsRequest};
use beryl_core::project::Project;

const USER: &str = "user:local";

fn req(frame: &str, ops: Vec<Op>) -> OpsRequest {
    OpsRequest { frame: frame.into(), rev: None, ops, mutation_id: None }
}

fn colour(name: &str, light: &str, dark: Option<&str>) -> Token {
    Token { name: name.into(), kind: TokenKind::Color, light: light.into(), dark: dark.map(Into::into), ..Token::default() }
}

#[test]
fn tokens_and_screens_persist_and_feed_the_frame_css() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = {
        let mut p = Project::create(tmp.path(), "System").unwrap();
        assert_eq!(p.screens().len(), 3, "the default screens until the project sets its own");
        p.put_token(colour("ink", "#111111", Some("#eeeeee")), None, USER).unwrap();
        p.put_token(
            Token {
                name: "type-body".into(),
                kind: TokenKind::Typography,
                typography: Some(TypeStyle {
                    family: "Inter".into(),
                    size: "15px".into(),
                    weight: "400".into(),
                    line_height: "1.5".into(),
                    tracking: String::new(),
                }),
                ..Token::default()
            },
            None,
            USER,
        )
        .unwrap();
        assert!(p.put_token(colour("Bad", "#fff", None), None, USER).is_err());
        assert!(p.put_token(colour("ok", "url(javascript:x)", None), None, USER).is_err());
        // Renaming replaces the old entry.
        p.put_token(colour("ink-strong", "#111111", Some("#eeeeee")), Some("ink"), USER).unwrap();
        p.set_screens(vec![Screen { id: "watch".into(), name: "Watch".into(), width: 198.0, height: 242.0, order: 0.0 }], USER)
            .unwrap();
        p.dir.clone()
    };
    let p = Project::open(&dir).unwrap();
    let names: Vec<String> = p.tokens().into_iter().map(|t| t.name).collect();
    assert_eq!(names, vec!["ink-strong", "type-body"]);
    assert_eq!(p.screens().len(), 1);
    assert_eq!(p.screens()[0].name, "Watch");
    let css = p.tokens_css();
    assert!(css.contains("--ink-strong:#111111;"), "{css}");
    assert!(css.contains("[data-b-theme=\"dark\"]{--ink-strong:#eeeeee;}"), "{css}");
    assert!(css.contains("--type-body-tracking:normal;"), "{css}");
}

#[test]
fn frames_record_screen_and_theme_and_dark_frames_serialize_their_theme() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Links").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p.create_frame(&page, USER, Some("Home"), FrameBox { x: 0.0, y: 0.0, w: 390.0, h: 844.0 }).unwrap();
    let link = |k: &str, v: Option<&str>| Entries(vec![(k.to_owned(), v.map(str::to_owned))]);
    p.apply_ops(&page, &req(&frame, vec![Op::SetLink { ids: vec![frame.clone()], link: link("screen", Some("phone")) }]), USER)
        .unwrap();
    p.apply_ops(&page, &req(&frame, vec![Op::SetLink { ids: vec![frame.clone()], link: link("theme", Some("dark")) }]), USER)
        .unwrap();
    let n = p.page(&page).unwrap().node(&frame).unwrap();
    assert_eq!(n.link, vec![("screen".to_owned(), "phone".to_owned()), ("theme".to_owned(), "dark".to_owned())]);
    let html = p.html(&page, &frame, false).unwrap();
    assert!(html.contains("data-b-theme=\"dark\""), "{html}");
    assert!(!html.contains("data-b-screen"), "screen is metadata only: {html}");
    assert!(p.html(&page, &frame, true).unwrap().contains("data-b-screen=\"phone\""));
    // Refusals name the problem.
    let bad = p.apply_ops(&page, &req(&frame, vec![Op::SetLink { ids: vec![frame.clone()], link: link("theme", Some("sepia")) }]), USER);
    assert!(bad.unwrap_err().to_string().contains("light or dark"));
    let bad = p.apply_ops(&page, &req(&frame, vec![Op::SetLink { ids: vec![frame.clone()], link: link("component", Some("x")) }]), USER);
    assert!(bad.is_err(), "component links are not set by hand");
    // Undo takes the theme back off (with the frame itself when the writes were one quick step).
    assert!(p.undo(&page, "user:local").unwrap());
    if let Some(n) = p.page(&page).unwrap().node(&frame) {
        assert!(!n.link.iter().any(|(k, _)| k == "theme"), "{:?}", n.link);
    }
}

#[test]
fn a_theme_pastes_into_another_project() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Project::create(tmp.path(), "A").unwrap();
    let mut b = Project::create(tmp.path(), "B").unwrap();
    a.put_token(colour("accent", "oklch(0.6 0.15 250)", None), None, USER).unwrap();
    b.put_token(colour("legacy", "#000", None), None, USER).unwrap();
    let text = serde_json::to_string(&a.theme()).unwrap();
    let theme = beryl_core::design::Theme::parse(&text).unwrap();
    assert!(b.apply_theme(&theme, false, USER).unwrap().is_empty());
    assert_eq!(b.tokens().len(), 2);
    assert_eq!(b.apply_theme(&theme, true, USER).unwrap(), vec!["legacy".to_owned()]);
    assert_eq!(b.tokens().len(), 1);
}
