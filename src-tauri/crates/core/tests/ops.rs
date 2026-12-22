// SPDX-License-Identifier: AGPL-3.0-only
//! The ops engine: atomicity, ids, deltas, conflicts and claims.

use beryl_core::html::SerializeOpts;
use beryl_core::model::FrameBox;
use beryl_core::ops::{Claims, Entries, NoClaims, Op, OpsRequest, OpsResult, Position, apply_ops};
use beryl_core::page::Page;

const USER: &str = "user:local";
const AGENT: &str = "agent:s1/turn:t1";

fn setup() -> (Page, String) {
    let mut p = Page::new("p1");
    let (f, _) = p.create_frame(USER, Some("Home"), FrameBox { x: 0.0, y: 0.0, w: 390.0, h: 844.0 });
    (p, f)
}

fn run(p: &mut Page, frame: &str, ops: Vec<Op>) -> OpsResult {
    apply_ops(p, &OpsRequest { frame: frame.into(), rev: None, ops, mutation_id: None }, AGENT, "agent:s1", &NoClaims)
        .expect("ops apply")
}

fn insert(p: &mut Page, parent: &str, html: &str) -> OpsResult {
    let frame = p.frame_of(parent).unwrap();
    run(p, &frame, vec![Op::InsertHtml { parent: parent.into(), html: html.into(), position: Position::Last }])
}

fn html(p: &Page, id: &str) -> String {
    p.html(id, SerializeOpts::default())
}

#[test]
fn insert_returns_only_deltas_and_serializes() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, r#"<header class="flex p-4"><h1>Hello</h1><nav><a href="/x">Docs</a></nav></header>"#);
    assert!(r.applied);
    assert_eq!(r.created.len(), 3, "{r:?}"); // header, h1, nav (a text layer with a link run)
    assert!(r.changed.is_empty(), "{:?}", r.changed);
    assert!(r.dropped.iter().any(|d| d.contains("href on <a>")));
    let h = html(&p, &r.created[0]);
    assert!(h.starts_with(&format!("<header data-b-id=\"{}\" style=\"display: flex; padding: 1rem\"><h1", r.created[0])), "{h}");
    assert_eq!(r.rev, p.rev(&f));
}

#[test]
fn a_bad_op_writes_nothing() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, "<div><p>One</p></div>");
    let div = r.created[0].clone();
    let before = html(&p, &f);
    let rev = p.rev(&f);
    let err = apply_ops(
        &mut p,
        &OpsRequest {
            frame: f.clone(),
            rev: None,
            ops: vec![
                Op::SetStyles { id: div.clone(), styles: Entries::from([("color", Some("red"))]) },
                Op::SetStyles { id: div.clone(), styles: Entries::from([("colour", Some("red"))]) },
            ],
            mutation_id: None,
        },
        AGENT,
        "agent:s1",
        &NoClaims,
    )
    .unwrap_err();
    assert_eq!(err.op, 1);
    assert!(err.message.contains("colour"), "{}", err.message);
    assert_eq!(html(&p, &f), before);
    assert_eq!(p.rev(&f), rev);
}

#[test]
fn duplicate_returns_an_id_map_for_the_whole_subtree() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, "<ul><li>A</li><li>B</li></ul>");
    let ul = r.created[0].clone();
    let d = run(&mut p, &f, vec![Op::Duplicate { id: ul.clone(), position: None }]);
    assert_eq!(d.id_map.len(), 3);
    assert_eq!(d.id_map[0].0, ul);
    let copy = &d.id_map[0].1;
    assert_eq!(p.child_ids(Some(&f)), vec![ul.clone(), copy.clone()]);
    assert_eq!(html(&p, copy).replace(copy, &ul).len(), html(&p, &ul).len());
    assert_eq!(p.child_ids(Some(copy)).len(), 2);
}

#[test]
fn moves_reparents_and_refuses_cycles() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, "<section><div><p>x</p></div></section><aside></aside>");
    let (section, div, aside) = (r.created[0].clone(), r.created[1].clone(), r.created[3].clone());
    run(&mut p, &f, vec![Op::Move { id: aside.clone(), position: Position::First }]);
    assert_eq!(p.child_ids(Some(&f)), vec![aside.clone(), section.clone()]);
    run(&mut p, &f, vec![Op::Reparent { id: div.clone(), parent: aside.clone(), position: Position::Last }]);
    assert_eq!(p.child_ids(Some(&aside)), vec![div.clone()]);
    let err = apply_ops(
        &mut p,
        &OpsRequest {
            frame: f.clone(),
            rev: None,
            ops: vec![Op::Reparent { id: aside.clone(), parent: div.clone(), position: Position::Last }],
            mutation_id: None,
        },
        AGENT,
        "agent:s1",
        &NoClaims,
    )
    .unwrap_err();
    assert!(err.message.contains("cannot hold itself"), "{}", err.message);
}

#[test]
fn replace_html_keeps_the_layer_id() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, "<div><p>Old</p></div>");
    let div = r.created[0].clone();
    let rr = run(&mut p, &f, vec![Op::ReplaceHtml { id: div.clone(), html: "<section><h2>New</h2></section>".into() }]);
    assert!(rr.deleted.contains(&r.created[1]));
    let h = html(&p, &div);
    assert!(h.starts_with(&format!("<section data-b-id=\"{div}\"><h2")), "{h}");
}

#[test]
fn set_text_edits_text_and_turns_empty_elements_into_text() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, "<p>Hello world</p><div></div>");
    let (para, div) = (r.created[0].clone(), r.created[1].clone());
    run(&mut p, &f, vec![Op::SetText { id: para.clone(), text: Some("Hello there\nworld".into()), runs: None }]);
    assert_eq!(html(&p, &para), format!("<p data-b-id=\"{para}\">Hello there<br>world</p>"));
    run(&mut p, &f, vec![Op::SetText { id: div.clone(), text: Some("Now text".into()), runs: None }]);
    assert_eq!(html(&p, &div), format!("<div data-b-id=\"{div}\">Now text</div>"));
}

#[test]
fn the_frame_itself_cannot_be_deleted_here() {
    let (mut p, f) = setup();
    let err = apply_ops(
        &mut p,
        &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::Delete { ids: vec![f.clone()] }], mutation_id: None },
        AGENT,
        "agent:s1",
        &NoClaims,
    )
    .unwrap_err();
    assert!(err.message.contains("delete_frames"));
}

#[test]
fn stale_revisions_conflict_unless_the_write_commutes() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, "<div></div><span>s</span>");
    let (div, span) = (r.created[0].clone(), r.created[1].clone());
    let read_rev = p.rev(&f);
    // Someone else edits the span.
    run(&mut p, &f, vec![Op::SetStyles { id: span.clone(), styles: Entries::from([("color", Some("red"))]) }]);
    let req = |ops| OpsRequest { frame: f.clone(), rev: Some(read_rev), ops, mutation_id: None };
    // A style on the untouched div still lands.
    let ok = apply_ops(&mut p, &req(vec![Op::SetStyles { id: div.clone(), styles: Entries::from([("color", Some("blue"))]) }]), AGENT, "agent:s1", &NoClaims).unwrap();
    assert!(ok.applied);
    // A style on the span (changed since) conflicts, and so does any structural op.
    let c = apply_ops(&mut p, &req(vec![Op::SetStyles { id: span.clone(), styles: Entries::from([("color", Some("blue"))]) }]), AGENT, "agent:s1", &NoClaims).unwrap();
    assert!(!c.applied);
    assert_eq!(c.conflicts[0].id, span);
    assert!(!c.fresh.is_empty());
    let c2 = apply_ops(&mut p, &req(vec![Op::Delete { ids: vec![div.clone()] }]), AGENT, "agent:s1", &NoClaims).unwrap();
    assert!(!c2.applied);
}

struct One(String, String);
impl Claims for One {
    fn owner(&self, id: &str) -> Option<String> {
        (id == self.0).then(|| self.1.clone())
    }
}

#[test]
fn claimed_subtrees_refuse_other_agents_but_not_users() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, "<div><p>x</p></div>");
    let (div, para) = (r.created[0].clone(), r.created[1].clone());
    let claims = One(div.clone(), "agent:other".into());
    let req = OpsRequest {
        frame: f.clone(),
        rev: None,
        ops: vec![Op::SetStyles { id: para.clone(), styles: Entries::from([("color", Some("red"))]) }],
        mutation_id: None,
    };
    let err = apply_ops(&mut p, &req, AGENT, "agent:s1", &claims).unwrap_err();
    assert!(err.message.contains("claimed by agent:other"));
    assert!(apply_ops(&mut p, &req, "agent:other/turn:9", "agent:other", &claims).is_ok());
    assert!(apply_ops(&mut p, &req, USER, "user:local", &claims).is_ok());
}

#[test]
fn ops_parse_from_agent_json_in_order() {
    let json = r#"{"frame":"f","rev":3,"mutationId":"m1","ops":[
        {"op":"set_styles","id":"a","styles":{"padding":"8px","color":null}},
        {"op":"insert_html","parent":"a","html":"<p>x</p>","position":{"before":"b"}},
        {"op":"move","id":"a","position":"first"}]}"#;
    let req: OpsRequest = serde_json::from_str(json).unwrap();
    assert_eq!(req.mutation_id.as_deref(), Some("m1"));
    match &req.ops[0] {
        Op::SetStyles { styles, .. } => assert_eq!(styles.0, vec![("padding".into(), Some("8px".into())), ("color".into(), None)]),
        o => panic!("{o:?}"),
    }
    assert!(matches!(&req.ops[1], Op::InsertHtml { position: Position::Before(b), .. } if b == "b"));
}

#[test]
fn actionable_errors_and_standard_css_none_resets() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, "<div><h2>Pricing</h2><p>Simple plans</p></div>");
    let (container, heading, para) = (r.created[0].clone(), r.created[1].clone(), r.created[2].clone());

    // set_text on a container names the text layer ids inside it.
    let err = apply_ops(
        &mut p,
        &OpsRequest {
            frame: f.clone(),
            rev: None,
            ops: vec![Op::SetText { id: container.clone(), text: Some("New".into()), runs: None }],
            mutation_id: None,
        },
        AGENT,
        "agent:s1",
        &NoClaims,
    )
    .unwrap_err();
    assert!(err.message.contains(&heading) && err.message.contains("Pricing"), "{}", err.message);
    assert!(err.message.contains(&para) && err.message.contains("Simple plans"), "{}", err.message);

    // set_attributes refusing `class` explicitly suggests `set_styles`.
    let err = apply_ops(
        &mut p,
        &OpsRequest {
            frame: f.clone(),
            rev: None,
            ops: vec![Op::SetAttributes { id: container.clone(), attributes: Entries::from([("class", Some("p-4"))]) }],
            mutation_id: None,
        },
        AGENT,
        "agent:s1",
        &NoClaims,
    )
    .unwrap_err();
    assert!(err.message.contains("set_styles"), "{}", err.message);

    // Standard CSS resets like `box-shadow: none` and `backdrop-filter: none` are accepted.
    let ok = apply_ops(
        &mut p,
        &OpsRequest {
            frame: f.clone(),
            rev: None,
            ops: vec![Op::SetStyles {
                id: container,
                styles: Entries::from([
                    ("box-shadow", Some("none")),
                    ("text-shadow", Some("none")),
                    ("backdrop-filter", Some("none")),
                    ("border", Some("none")),
                    ("outline", Some("none")),
                ]),
            }],
            mutation_id: None,
        },
        AGENT,
        "agent:s1",
        &NoClaims,
    )
    .unwrap();
    assert!(ok.applied);
}

/// Agents' reports (D-233): an empty inline element that draws something (a status dot) stays a
/// layer, inside a line of text too, instead of vanishing with nothing listed under dropped.
#[test]
fn a_status_dot_inside_text_is_kept() {
    let dot = r#"<span style="display:inline-block;width:6px;height:6px;border-radius:50%;background:#16A34A"></span>"#;
    for h in [format!(r#"<p>Online {dot} now</p>"#), format!(r#"<div style="display:flex;gap:6px">{dot}<span>Live</span></div>"#)] {
        let (mut p, f) = setup();
        insert(&mut p, &f, &h);
        let out = html(&p, &f);
        assert!(out.contains("border-radius: 50%") && out.contains("#16A34A"), "{out}");
    }
    // An empty span that draws nothing is still just text styling.
    let (mut p, f) = setup();
    insert(&mut p, &f, r#"<p>Plain <span style="color:red"></span>text</p>"#);
    assert!(html(&p, &f).contains(">Plain text</p>"), "{}", html(&p, &f));
}

/// An agent that miscopies the case of an id is told the right one, and nothing changes.
#[test]
fn a_layer_id_in_the_wrong_case_is_pointed_out() {
    let (mut p, f) = setup();
    let wrong: String = f.chars().map(|c| if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect();
    let req = |id: &str| OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::Delete { ids: vec![id.into()] }], mutation_id: None };
    let err = apply_ops(&mut p, &req(&wrong), AGENT, "agent:s1", &NoClaims).unwrap_err();
    assert!(format!("{err:?}").contains(&format!("did you mean {f}?")), "{err:?}");
    let err = apply_ops(&mut p, &req("nothere1"), AGENT, "agent:s1", &NoClaims).unwrap_err();
    assert!(!format!("{err:?}").contains("did you mean"), "{err:?}");
}

/// create_frame records which agent made a frame (`by`): set_link takes it (D-229, D-233).
#[test]
fn set_link_takes_the_agent_that_made_a_frame() {
    let (mut p, f) = setup();
    let r = run(&mut p, &f, vec![Op::SetLink { ids: vec![f.clone()], link: Entries(vec![("by".into(), Some("claude-code".into())), ("theme".into(), Some("dark".into()))]) }]);
    assert!(r.applied);
    let bad = apply_ops(&mut p, &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::SetLink { ids: vec![f.clone()], link: Entries(vec![("by".into(), Some("a b".into()))]) }], mutation_id: None }, AGENT, "agent:s1", &NoClaims);
    assert!(bad.is_err());
}

/// ARIA attributes stay on layers (tabs keep aria-selected through to code), with tabindex.
#[test]
fn aria_attributes_are_kept() {
    let (mut p, f) = setup();
    let r = insert(&mut p, &f, r#"<div role="tablist"><button role="tab" aria-selected="true" aria-controls="p1" tabindex="0">One</button></div>"#);
    let out = html(&p, &f);
    assert!(out.contains(r#"aria-selected="true""#) && out.contains(r#"aria-controls="p1""#) && out.contains(r#"tabindex="0""#), "{out}");
    assert!(!r.dropped.iter().any(|d| d.contains("aria")), "{:?}", r.dropped);
    // set_attributes takes them too (set_attributes_matching uses it).
    let button = r.created.iter().find(|id| p.node(id).is_some_and(|n| n.tag == "button")).unwrap().clone();
    let attributes: Entries = serde_json::from_value(serde_json::json!({"aria-expanded": "false"})).unwrap();
    run(&mut p, &f, vec![Op::SetAttributes { id: button, attributes }]);
    assert!(html(&p, &f).contains(r#"aria-expanded="false""#));
}
