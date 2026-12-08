// SPDX-License-Identifier: AGPL-3.0-only
//! Taste boards in a project (step 10, D-159): a measured taste becomes tokens, an active taste
//! and per-frame tastes, a board of editable frames, and DESIGN.md.

use beryl_core::components::link;
use beryl_core::model::FrameBox;
use beryl_core::project::Project;
use beryl_core::taste::{self, Digest, SourceKind, Tally, TasteSource, TypeUse};

const USER: &str = "user:local";

fn picture() -> Vec<u8> {
    let mut px = Vec::new();
    for y in 0..80 {
        for _ in 0..120 {
            let c: [u8; 3] = if y < 52 { [0x10, 0x14, 0x1c] } else if y < 72 { [0xe8, 0xe4, 0xda] } else { [0x3d, 0x8b, 0xff] };
            px.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    px
}

fn tally(v: &str, w: f64) -> Tally {
    Tally { value: v.into(), weight: w, sample: None }
}

#[test]
fn a_picture_becomes_a_taste_tokens_and_a_board() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Tastes").unwrap();
    let draft = taste::from_palette("Night poster", TasteSource { kind: SourceKind::Image, label: "poster.png".into() }, &taste::palette(&picture(), 120, 80));
    let t = p.put_taste(draft, USER).unwrap();
    assert!(t.id.starts_with('t'));
    assert_eq!(t.value("ground"), Some("#10141c"));
    // Values became the token group.
    let group: Vec<String> = p.tokens().into_iter().filter(|k| k.group.as_deref() == Some("taste-night-poster")).map(|k| k.name).collect();
    assert!(group.contains(&"night-poster-ground".to_owned()) && group.contains(&"night-poster-accent".to_owned()), "{group:?}");

    // The board: a page of frames, each linked to the taste.
    let (page, frames) = p.build_taste_board(&t.id, USER).unwrap();
    assert!(frames.len() >= 5);
    let pg = p.page(&page).unwrap();
    let names: Vec<String> = frames.iter().map(|f| pg.node(f).unwrap().name.unwrap_or_default()).collect();
    assert!(names[0].starts_with("Palette"), "{names:?}");
    assert!(names.iter().any(|n| n.starts_with("Signature")) && names.iter().any(|n| n.starts_with("Application")));
    assert!(frames.iter().all(|f| link(&pg.node(f).unwrap(), "taste") == Some(t.id.as_str())));
    assert!(!pg.child_ids(Some(&frames[0])).is_empty(), "pieces hold real layers");
    // Rebuilding reuses the page and replaces the pieces.
    let (again, frames2) = p.build_taste_board(&t.id, USER).unwrap();
    assert_eq!(again, page);
    assert_eq!(p.page(&page).unwrap().child_ids(None).len(), frames2.len());
    assert_eq!(p.taste(&t.id).unwrap().board.as_deref(), Some(page.as_str()));

    // Active, per frame, and in context.
    p.set_active_taste(Some("night poster"), USER).unwrap();
    assert_eq!(p.active_taste().unwrap().id, t.id);
    let home = p.pages()[0].id.clone();
    let f = p.create_frame(&home, USER, Some("Home"), FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
    assert_eq!(p.taste_for(&home, &f).unwrap().id, t.id);
    let lines = taste::context_lines(&t);
    assert!(lines.len() <= 15 && lines.iter().any(|l| l.starts_with("Rules:")));

    // DESIGN.md carries the active taste's rules and its tokens.
    let md = p.design_md();
    assert!(md.contains("## Taste: Night poster") && md.contains("`--night-poster-ink`"), "{md}");

    // Removing it takes its tokens.
    p.remove_taste(&t.id, USER).unwrap();
    assert!(p.tokens().iter().all(|k| k.group.as_deref() != Some("taste-night-poster")));
    assert!(p.tastes().is_empty());
}

#[test]
fn a_page_digest_drafts_type_states_and_numeric_rules() {
    let d = Digest {
        title: "Example".into(),
        url: "https://example.com".into(),
        background: Some("#0b0b0c".into()),
        types: vec![
            TypeUse { family: "Söhne".into(), size: 15.0, line: 1.6, weight: 400, tracking: -0.01, tag: "p".into(), chars: 4000.0, sample: "Body".into(), ..Default::default() },
            TypeUse { family: "Söhne".into(), size: 44.0, line: 1.05, weight: 500, tracking: -0.025, tag: "h1".into(), chars: 60.0, sample: "Head".into(), ..Default::default() },
            TypeUse { family: "SF Mono".into(), size: 13.0, line: 1.5, weight: 400, tag: "code".into(), chars: 300.0, ..Default::default() },
        ],
        ink: vec![tally("#ededed", 3000.0), tally("#a1a1a1", 1200.0)],
        fill: vec![tally("#0b0b0c", 900.0), tally("#121214", 300.0), tally("#3e63dd", 12.0)],
        lines: vec![tally("1px #ffffff @ 8%", 40.0)],
        radius: vec![tally("6px", 30.0), tally("10px", 8.0)],
        spacing: vec![tally("8px", 50.0), tally("16px", 40.0), tally("24px", 20.0)],
        transitions: vec![tally("color 120ms ease-out", 12.0)],
        ..Default::default()
    };
    let t = taste::validate(taste::from_digest("Docs", TasteSource { kind: SourceKind::Url, label: "example.com".into() }, &d, None)).unwrap();
    assert_eq!(t.value("ground"), Some("#0b0b0c"));
    assert_eq!(t.value("ink"), Some("#ededed"));
    assert_eq!(t.value("radius"), Some("6px"));
    assert_eq!(t.value("ease"), Some("120ms ease-out"));
    assert!(t.value("sans").unwrap().contains("Inter"), "Söhne swaps to an open face");
    assert!(t.swaps.iter().any(|s| s.starts_with("Söhne → Inter")));
    assert!(t.rules.iter().any(|r| r.contains("Headings 500 at 44")), "{:?}", t.rules);
    assert_eq!(t.type_scale[0].role, "display");
    let pieces = taste::board(&t);
    let kinds: Vec<&str> = pieces.iter().map(|p| p.name.split(' ').next().unwrap()).collect();
    for k in ["Palette", "Fonts", "Type", "Signature", "Button", "Application"] {
        assert!(kinds.contains(&k), "{k} in {kinds:?}");
    }
    assert!(pieces.iter().all(|p| p.w <= 960.0));
    assert!(pieces.iter().all(|p| !p.html.contains("Example")), "the source's words never appear");
}

#[test]
fn adherence_finds_what_breaks_the_taste() {
    let d = Digest {
        background: Some("#0b0b0c".into()),
        types: vec![TypeUse { family: "Inter".into(), size: 15.0, line: 1.6, weight: 400, chars: 900.0, ..Default::default() }],
        ink: vec![tally("#ededed", 900.0), tally("#a1a1a1", 300.0)],
        fill: vec![tally("#0b0b0c", 900.0), tally("#3e63dd", 20.0)],
        radius: vec![tally("6px", 10.0)],
        ..Default::default()
    };
    let t = taste::validate(taste::from_digest("Dark", TasteSource { kind: SourceKind::Url, label: "x".into() }, &d, None)).unwrap();
    // A screen built from the taste's own values follows it.
    let good = Digest {
        types: vec![TypeUse { family: "Inter".into(), size: 32.0, weight: 400, ..Default::default() }],
        ink: vec![tally("#ededed", 100.0), tally("#c4c4c4", 40.0)],
        fill: vec![tally("#0b0b0c", 500.0), tally("#3e63dd", 20.0)],
        radius: vec![tally("6px", 4.0)],
        ..Default::default()
    };
    let r = taste::adherence(&t, &good);
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    assert!(r.checks >= 4);
    // One that strays is caught, rule by rule.
    let bad = Digest {
        types: vec![TypeUse { family: "Comic Sans MS".into(), size: 32.0, weight: 800, ..Default::default() }],
        ink: vec![tally("#ff00aa", 100.0)],
        fill: vec![tally("#0b0b0c", 100.0), tally("#3e63dd", 100.0)],
        radius: vec![tally("20px", 4.0)],
        shadow: vec![tally("0px 8px 24px rgba(0, 0, 0, 0.4)", 3.0)],
        ..Default::default()
    };
    let r = taste::adherence(&t, &bad);
    let kinds: Vec<&str> = r.findings.iter().map(|f| f.kind.as_str()).collect();
    for k in ["colour", "font", "radius", "weight", "shadow", "accent"] {
        assert!(kinds.contains(&k), "{k} in {kinds:?}");
    }
}
