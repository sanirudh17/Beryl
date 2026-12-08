// SPDX-License-Identifier: AGPL-3.0-only
//! Property tests (PLAN step 2):
//! - random op sequences serialize → parse → serialize to the same bytes;
//! - undo after an op batch restores the page exactly (undo ∘ do = id);
//! - two replicas applying concurrent random ops converge, with no cycles and no orphans.

use beryl_core::history::{is_well_formed, repair};
use beryl_core::html::SerializeOpts;
use beryl_core::model::{FrameBox, Kind};
use beryl_core::ops::{Entries, NoClaims, Op, OpsRequest, Position, apply_ops};
use beryl_core::page::Page;
use proptest::prelude::*;

const SNIPPETS: &[&str] = &[
    "<div class=\"flex gap-2 p-4\"><p>Hello <strong>world</strong></p><span>tag</span></div>",
    "<section><h2>Title</h2><ul><li>One</li><li>Two <em>2</em></li></ul></section>",
    "<button class=\"rounded-lg px-3 py-1 bg-zinc-900 text-white\">Buy</button>",
    "<img alt=\"A\" style=\"width: 40px; height: 40px\">",
    "<div><div><p>Nested</p></div></div>",
    "<p>Line one<br>line two</p>",
    "<svg viewBox=\"0 0 4 4\"><rect width=\"4\" height=\"4\" fill=\"#000\"></rect></svg>",
];

const COLOURS: &[&str] = &["red", "#0a0a0a", "oklch(0.7 0.1 200)", "var(--ink)"];

/// One random step, read against the page's current nodes so it is usually valid.
#[derive(Debug, Clone)]
struct Step(u8, u16, u16, u8);

fn steps() -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec((0u8..9, any::<u16>(), any::<u16>(), any::<u8>()).prop_map(|(a, b, c, d)| Step(a, b, c, d)), 1..24)
}

fn nodes_of(p: &Page, f: &str) -> Vec<String> {
    let mut v = p.subtree(f);
    v.retain(|id| id != f);
    v
}

fn containers(p: &Page, f: &str) -> Vec<String> {
    let mut v: Vec<String> = p
        .subtree(f)
        .into_iter()
        .filter(|id| p.kind(id).is_some_and(|k| k == Kind::El || k == Kind::Frame) && !matches!(p.tag(id), Some("img" | "br" | "hr" | "input" | "col")))
        .collect();
    v.sort();
    v
}

fn to_op(p: &Page, f: &str, s: &Step) -> Option<Op> {
    let nodes = nodes_of(p, f);
    let conts = containers(p, f);
    let pick = |v: &[String], i: u16| (!v.is_empty()).then(|| v[i as usize % v.len()].clone());
    Some(match s.0 {
        0 | 1 => Op::InsertHtml {
            parent: pick(&conts, s.1)?,
            html: SNIPPETS[s.3 as usize % SNIPPETS.len()].into(),
            position: if s.2.is_multiple_of(2) { Position::First } else { Position::Last },
        },
        2 => Op::SetStyles {
            id: pick(&nodes, s.1)?,
            styles: Entries(vec![
                ("color".into(), Some(COLOURS[s.3 as usize % COLOURS.len()].into())),
                ("padding".into(), if s.2.is_multiple_of(3) { None } else { Some(format!("{}px", s.2 % 24)) }),
            ]),
        },
        3 => {
            let texts: Vec<String> = nodes.iter().filter(|id| p.kind(id) == Some(Kind::Text)).cloned().collect();
            Op::SetText { id: pick(&texts, s.1)?, text: Some(format!("text {}", s.2)), runs: None }
        }
        4 => Op::Move { id: pick(&nodes, s.1)?, position: if s.3.is_multiple_of(2) { Position::First } else { Position::Last } },
        5 => Op::Reparent { id: pick(&nodes, s.1)?, parent: pick(&conts, s.2)?, position: Position::Index(s.3 as u32 % 3) },
        6 => Op::Duplicate { id: pick(&nodes, s.1)?, position: None },
        7 => Op::Delete { ids: vec![pick(&nodes, s.1)?] },
        _ => Op::Rename { id: pick(&nodes, s.1)?, name: Some(format!("Layer {}", s.2)) },
    })
}

fn apply_steps(p: &mut Page, f: &str, steps: &[Step], origin: &str) {
    for s in steps {
        if let Some(op) = to_op(p, f, s) {
            // Refusals (cycles, text parents…) are part of the contract: they write nothing.
            let _ = apply_ops(p, &OpsRequest { frame: f.into(), rev: None, ops: vec![op], mutation_id: None }, origin, "x", &NoClaims);
        }
    }
}

fn children_html(p: &Page, f: &str) -> String {
    p.child_ids(Some(f)).iter().map(|c| p.html(c, SerializeOpts { meta: true })).collect()
}

fn new_page(client: u64) -> (Page, String) {
    let mut p = Page::with_client("p", Some(client));
    let (f, _) = p.create_frame("user:local", Some("F"), FrameBox { x: 0.0, y: 0.0, w: 800.0, h: 600.0 });
    (p, f)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, .. ProptestConfig::default() })]

    #[test]
    fn serialize_parse_round_trip_is_stable(steps in steps()) {
        let (mut p, f) = new_page(1);
        apply_steps(&mut p, &f, &steps, "user:local");
        let html = children_html(&p, &f);
        let (mut q, g) = new_page(2);
        if !html.is_empty() {
            apply_ops(&mut q, &OpsRequest { frame: g.clone(), rev: None, ops: vec![Op::InsertHtml { parent: g.clone(), html: html.clone(), position: Position::Last }], mutation_id: None }, "user:local", "x", &NoClaims).unwrap();
        }
        prop_assert_eq!(children_html(&q, &g), html);
    }

    #[test]
    fn undo_after_do_is_identity(setup in steps(), batch in steps()) {
        let (mut p, f) = new_page(1);
        apply_steps(&mut p, &f, &setup, "user:local");
        let before = p.html(&f, SerializeOpts { meta: true });
        let snap = p.snapshot();
        apply_steps(&mut p, &f, &batch, "agent:a/turn:1");
        while p.undo("agent:a").is_some() {}
        prop_assert_eq!(p.html(&f, SerializeOpts { meta: true }), before);
        prop_assert_eq!(p.snapshot(), snap);
    }

    #[test]
    fn concurrent_replicas_converge_without_cycles_or_orphans(setup in steps(), a_steps in steps(), b_steps in steps()) {
        let (mut a, f) = new_page(1);
        apply_steps(&mut a, &f, &setup, "user:a");
        let mut b = Page::with_client("p", Some(2));
        b.apply_update(&a.encode_state(), "remote:a").unwrap();
        // Concurrent edits.
        apply_steps(&mut a, &f, &a_steps, "user:a");
        apply_steps(&mut b, &f, &b_steps, "user:b");
        // Exchange, repair, exchange again (repairs are writes too), repair until quiet.
        for _ in 0..3 {
            let to_b = a.encode_diff(&b.state_vector());
            let to_a = b.encode_diff(&a.state_vector());
            b.apply_update(&to_b, "remote:a").unwrap();
            a.apply_update(&to_a, "remote:b").unwrap();
            repair(&mut a, "system:repair");
            repair(&mut b, "system:repair");
        }
        let to_b = a.encode_diff(&b.state_vector());
        let to_a = b.encode_diff(&a.state_vector());
        b.apply_update(&to_b, "remote:a").unwrap();
        a.apply_update(&to_a, "remote:b").unwrap();
        prop_assert!(is_well_formed(&a), "cycles or orphans on a");
        prop_assert!(is_well_formed(&b), "cycles or orphans on b");
        prop_assert_eq!(a.snapshot(), b.snapshot());
        prop_assert_eq!(a.html(&f, SerializeOpts { meta: true }), b.html(&f, SerializeOpts { meta: true }));
    }
}

/// Regression: the shrunk case from props.proptest-regressions, which lost a character on undo about
/// every second run (an agent's text edits split items, then the parent was deleted). Agents now
/// replace whole texts (model::set_runs), so 200 replays must all undo exactly.
#[test]
fn undo_of_text_edits_then_parent_delete_is_exact() {
    let s = |v: &[(u8, u16, u16, u8)]| v.iter().map(|&(a, b, c, d)| Step(a, b, c, d)).collect::<Vec<_>>();
    let setup = s(&[(3,37610,58874,51),(0,16503,39765,213),(1,53133,58404,62),(1,35275,7763,145),(1,18499,2126,40),(1,7948,3355,242),(8,11587,51878,250),(3,6318,14279,241),(5,48154,11294,178),(6,12780,17849,128),(5,4495,25892,187),(1,39239,55253,59),(6,2184,62870,220),(3,6034,63503,171),(6,41297,36147,35),(1,29772,11386,52),(5,45353,6813,158),(8,22829,36462,77),(8,60474,50110,50),(4,57291,46035,59)]);
    let batch = s(&[(3,4958,6653,105),(7,24373,7271,92),(3,12163,45596,162),(6,36480,6674,112),(5,58236,20041,22),(2,3448,20724,123),(2,59359,35129,5),(3,2269,24208,196),(0,6017,31783,115),(4,14472,56628,59),(2,23623,44759,107),(3,57480,28697,180),(7,4219,32788,68),(3,63504,14159,166),(5,22116,39354,219),(7,30708,2057,188),(8,17564,32098,55),(0,12572,44577,125),(4,58237,7283,56)]);
    for run in 0..200 {
        let (mut p, f) = new_page(1);
        apply_steps(&mut p, &f, &setup, "user:local");
        let before = p.html(&f, SerializeOpts { meta: true });
        let _snap = p.snapshot();
        apply_steps(&mut p, &f, &batch, "agent:a/turn:1");
        while p.undo("agent:a").is_some() {}
        assert_eq!(p.html(&f, SerializeOpts { meta: true }), before, "run {run}");
    }
}
