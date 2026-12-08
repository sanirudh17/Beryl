// SPDX-License-Identifier: AGPL-3.0-only
//! Step 11 links (D-162): prototype targets, approval, mirrors and breakpoint overrides are
//! validated, stored, serialized for agents, and turned into container queries.

use beryl_core::html::SerializeOpts;
use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, NoClaims, Op, OpsRequest, Position, apply_ops};
use beryl_core::page::Page;

fn run(p: &mut Page, f: &str, ops: Vec<Op>) -> Result<(), String> {
    apply_ops(p, &OpsRequest { frame: f.into(), rev: None, ops, mutation_id: None }, "agent:a/turn:1", "a", &NoClaims)
        .map(|_| ())
        .map_err(|e| e.message)
}

fn link(id: &str, k: &str, v: &str) -> Op {
    Op::SetLink { ids: vec![id.into()], link: Entries(vec![(k.into(), Some(v.into()))]) }
}

#[test]
fn prototype_approval_and_breakpoint_links() {
    let mut p = Page::with_client("p", Some(1));
    let (f, _) = p.create_frame("user:local", Some("F"), FrameBox { x: 0.0, y: 0.0, w: 1200.0, h: 800.0 });
    let (g, _) = p.create_frame("user:local", Some("G"), FrameBox { x: 1300.0, y: 0.0, w: 390.0, h: 800.0 });
    run(&mut p, &f, vec![Op::InsertHtml { parent: f.clone(), html: "<button>Go</button>".into(), position: Position::Last }]).unwrap();
    let b = p.child_ids(Some(&f))[0].clone();

    run(&mut p, &f, vec![link(&b, "go", &g), link(&b, "go-anim", "slide-left"), link(&b, "go-ms", "250"), link(&f, "approval", "approved"), link(&f, "mirrors", "on")]).unwrap();
    run(&mut p, &f, vec![link(&b, "bp-390", "font-size: 12px; padding: 4px 8px; font-size: 13px")]).unwrap();

    assert!(run(&mut p, &f, vec![link(&b, "go-anim", "teleport")]).unwrap_err().contains("go-anim is one of"));
    assert!(run(&mut p, &f, vec![link(&f, "approval", "maybe")]).is_err());
    assert!(run(&mut p, &f, vec![link(&b, "bp-390", "colour: red")]).is_err());
    assert!(run(&mut p, &f, vec![link(&b, "bp-390", "background: url(https://x.y/z.png)")]).is_err());
    assert!(run(&mut p, &f, vec![link(&b, "bp-5", "color: red")]).is_err());

    let n = p.node(&b).unwrap();
    let get = |k: &str| n.link.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
    assert_eq!(get("go").as_deref(), Some(g.as_str()));
    // Later declarations of a property win, once.
    assert_eq!(get("bp-390").as_deref(), Some("padding:4px 8px;font-size:13px"));

    let html = p.html(&f, SerializeOpts { meta: true });
    assert!(html.contains(&format!("data-b-go=\"{g}\"")), "{html}");
    assert!(html.contains("data-b-approval=\"approved\""));
    assert!(html.contains("data-b-bp-390=\"padding:4px 8px;font-size:13px\""));
    // Never in what users export.
    assert!(!p.html(&f, SerializeOpts { meta: false }).contains("data-b-go"));

    let css = beryl_core::motion::responsive_css([(b.as_str(), n.link.as_slice())].into_iter());
    assert_eq!(css, format!("@container (max-width: 390px){{[data-b-id=\"{b}\"]{{padding:4px 8px!important;font-size:13px!important}}}}"));
}
