// SPDX-License-Identifier: AGPL-3.0-only
//! Components in a project (step 10, D-158): mains, instances that follow them, overrides,
//! properties and variants, slots, swaps, duplication, detaching and states.

use beryl_core::components::{Behaviour, Delta, PropDef, PropKind, StateDef, Variant, l, link};
use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, Op, OpsRequest, Position};
use beryl_core::project::{Adoption, Project};

const USER: &str = "user:local";

fn run(p: &mut Project, page: &str, frame: &str, ops: Vec<Op>) -> beryl_core::ops::OpsResult {
    p.apply_ops(page, &OpsRequest { frame: frame.into(), rev: None, ops, mutation_id: None }, USER).expect("ops apply")
}

fn styles(kv: &[(&str, &str)]) -> Entries {
    Entries(kv.iter().map(|(k, v)| ((*k).to_owned(), Some((*v).to_owned()))).collect())
}

struct Fixture {
    p: Project,
    page: String,
    a: String,
    b: String,
    main: String,
    label: String,
    icon: String,
    _tmp: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Components").unwrap();
    let page = p.pages()[0].id.clone();
    let a = p.create_frame(&page, USER, Some("Kit"), FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 400.0 }).unwrap();
    let b = p.create_frame(&page, USER, Some("Screen"), FrameBox { x: 500.0, y: 0.0, w: 400.0, h: 400.0 }).unwrap();
    let r = run(
        &mut p,
        &page,
        &a,
        vec![Op::InsertHtml {
            parent: a.clone(),
            html: r#"<div style="background: blue; padding: 8px; left: 12px"><p>Buy</p><div><p>*</p></div></div>"#.into(),
            position: Position::Last,
        }],
    );
    let main = r.created[0].clone();
    let kids = p.page(&page).unwrap().child_ids(Some(&main));
    let label = kids[0].clone();
    let icon = kids[1].clone();
    Fixture { p, page, a, b, main, label, icon, _tmp: tmp }
}

fn text(p: &mut Project, page: &str, id: &str) -> String {
    p.page(page).unwrap().node(id).unwrap().text.iter().map(|r| r.text.clone()).collect()
}

fn style(p: &mut Project, page: &str, id: &str, k: &str) -> Option<String> {
    p.page(page).unwrap().node(id).unwrap().style.into_iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

/// The instance layer mirroring main layer `src`.
fn mirror(p: &mut Project, page: &str, root: &str, src: &str) -> String {
    let pg = p.page(page).unwrap();
    pg.subtree(root).into_iter().find(|id| pg.node(id).is_some_and(|n| link(&n, l::SRC) == Some(src))).expect("mirrored")
}

#[test]
fn instances_follow_their_main_and_keep_their_overrides() {
    let Fixture { mut p, page, a, b, main, label, .. } = fixture();
    let c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    assert!(p.create_component(&page, &label, None, USER).is_err(), "a layer of a main is not a second main");
    let inst = p.create_instance(&page, &b, &c.id, None, &[], USER).unwrap();
    assert_eq!(style(&mut p, &page, &inst, "background").as_deref(), Some("blue"));
    assert_eq!(style(&mut p, &page, &inst, "left"), None, "placement is the instance's own");
    let ilabel = mirror(&mut p, &page, &inst, &label);
    assert_eq!(text(&mut p, &page, &ilabel), "Buy");

    // The instance changes its label; the main changes colour and label.
    run(&mut p, &page, &b, vec![Op::SetText { id: ilabel.clone(), text: Some("Pay".into()), runs: None }]);
    run(&mut p, &page, &a, vec![Op::SetStyles { id: main.clone(), styles: styles(&[("background", "green")]) }]);
    run(&mut p, &page, &a, vec![Op::SetText { id: label.clone(), text: Some("Purchase".into()), runs: None }]);
    assert_eq!(style(&mut p, &page, &inst, "background").as_deref(), Some("green"), "the main's change arrives");
    assert_eq!(text(&mut p, &page, &ilabel), "Pay", "the override stays");

    // Reset brings the main's text back.
    p.reset_instance(&page, &inst, None, USER).unwrap();
    assert_eq!(text(&mut p, &page, &ilabel), "Purchase");

    // A layer added to the main appears in the instance; one removed goes.
    let added = run(&mut p, &page, &a, vec![Op::InsertHtml { parent: main.clone(), html: "<b>New</b>".into(), position: Position::Last }]);
    let mirrored = mirror(&mut p, &page, &inst, &added.created[0]);
    run(&mut p, &page, &a, vec![Op::Delete { ids: vec![added.created[0].clone()] }]);
    assert!(!p.page(&page).unwrap().exists(&mirrored));

    // Undoing the main's change re-syncs the instance too.
    run(&mut p, &page, &a, vec![Op::SetStyles { id: main.clone(), styles: styles(&[("color", "white")]) }]);
    assert_eq!(style(&mut p, &page, &inst, "color").as_deref(), Some("white"));

    // The HTML carries the instance for states and agents.
    let html = p.html(&page, &b, false).unwrap();
    assert!(html.contains(&format!("data-b-instance=\"{}\"", c.id)), "{html}");
    assert!(html.contains(&format!("data-b-src=\"{label}\"")), "{html}");
}

#[test]
fn numbers_and_colours_are_css_variables() {
    let Fixture { mut p, page, b, main, .. } = fixture();
    let mut c = p.create_component(&page, &main, Some("Dial"), USER).unwrap();
    let dial = |name: &str, kind, default: &str, options: &[&str]| PropDef { name: name.into(), kind, default: default.into(), options: options.iter().map(|s| (*s).to_owned()).collect(), targets: vec![] };
    c.props = vec![dial("Dot size", PropKind::Number, "12", &["0", "40", "1", "px"]), dial("Ink", PropKind::Color, "#112233", &[])];
    let mut c = p.put_component(c, USER).unwrap();
    assert_eq!(style(&mut p, &page, &main, "--dot-size").as_deref(), Some("12px"), "the main shows the default");
    let inst = p.create_instance(&page, &b, &c.id, None, &[("Dot size".into(), "20".into())], USER).unwrap();
    assert_eq!(style(&mut p, &page, &inst, "--dot-size").as_deref(), Some("20px"));
    assert_eq!(style(&mut p, &page, &inst, "--ink").as_deref(), Some("#112233"));
    // Out of range is held at the end; not a number, not a colour is refused.
    p.set_instance_props(&page, &inst, &[("Dot size".into(), Some("99".into()))], None, USER).unwrap();
    assert_eq!(style(&mut p, &page, &inst, "--dot-size").as_deref(), Some("40px"));
    assert!(p.set_instance_props(&page, &inst, &[("Dot size".into(), Some("big".into()))], None, USER).is_err());
    assert!(p.set_instance_props(&page, &inst, &[("Ink".into(), Some("12px".into()))], None, USER).is_err());
    // A new default reaches instances that never chose; a removed property leaves nothing behind.
    c.props[1].default = "#445566".into();
    let mut c = p.put_component(c, USER).unwrap();
    assert_eq!(style(&mut p, &page, &inst, "--ink").as_deref(), Some("#445566"));
    c.props.remove(1);
    let mut c = p.put_component(c, USER).unwrap();
    assert_eq!(style(&mut p, &page, &main, "--ink"), None);
    assert_eq!(style(&mut p, &page, &inst, "--ink"), None);
    // Two names that make one variable, and an empty range, are refused.
    c.props.push(dial("dot-size", PropKind::Number, "1", &["0", "2", "1"]));
    assert!(p.put_component(c.clone(), USER).is_err());
    c.props[1] = dial("Gap", PropKind::Number, "1", &["2", "2", "1"]);
    assert!(p.put_component(c, USER).is_err());
}

#[test]
fn properties_variants_states_and_behaviour() {
    let Fixture { mut p, page, b, main, label, icon, .. } = fixture();
    let mut c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    c.props = vec![
        PropDef { name: "Size".into(), kind: PropKind::Variant, default: "md".into(), options: vec!["md".into(), "lg".into()], targets: vec![] },
        PropDef { name: "Icon".into(), kind: PropKind::Boolean, default: "true".into(), options: vec![], targets: vec![icon.clone()] },
        PropDef { name: "Label".into(), kind: PropKind::Text, default: String::new(), options: vec![], targets: vec![label.clone()] },
    ];
    c.variants = vec![Variant {
        when: vec![("Size".into(), "lg".into())],
        deltas: vec![Delta { node: main.clone(), styles: vec![("padding".into(), "16px".into())], ..Delta::default() }],
    }];
    c.states = vec![StateDef {
        state: "hover".into(),
        deltas: vec![Delta { node: main.clone(), styles: vec![("background".into(), "navy".into())], ..Delta::default() }],
    }];
    c.behaviour = Some(Behaviour::Switch);
    let c = p.put_component(c, USER).unwrap();
    let inst = p.create_instance(&page, &b, &c.id, None, &[("Size".into(), "lg".into())], USER).unwrap();
    assert_eq!(style(&mut p, &page, &inst, "padding").as_deref(), Some("16px"));
    p.set_instance_props(&page, &inst, &[("Icon".into(), Some("false".into())), ("Label".into(), Some("On".into()))], Some(Some("checked")), USER)
        .unwrap();
    let iicon = mirror(&mut p, &page, &inst, &icon);
    assert!(p.page(&page).unwrap().node(&iicon).unwrap().hidden);
    let ilabel = mirror(&mut p, &page, &inst, &label);
    assert_eq!(text(&mut p, &page, &ilabel), "On");
    assert!(p.set_instance_props(&page, &inst, &[("Size".into(), Some("xl".into()))], None, USER).is_err());
    // Back to the default size.
    p.set_instance_props(&page, &inst, &[("Size".into(), None)], None, USER).unwrap();
    assert_eq!(style(&mut p, &page, &inst, "padding").as_deref(), Some("8px"));

    let css = p.design_css();
    let root = format!("[data-b-instance=\"{}\"]", c.id);
    assert!(css.contains(&format!("{root}:hover,{root}[data-b-state=\"hover\"]{{background:navy !important}}")), "{css}");
    let html = p.html(&page, &b, false).unwrap();
    assert!(html.contains("role=\"switch\"") && html.contains("aria-checked=\"true\"") && html.contains("data-b-state=\"checked\""), "{html}");
}

#[test]
fn duplicate_detach_swap_and_no_cycles() {
    let Fixture { mut p, page, a, b, main, .. } = fixture();
    let c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    // Duplicating the main makes an instance.
    let r = run(&mut p, &page, &a, vec![Op::Duplicate { id: main.clone(), position: None }]);
    let copy = r.id_map.iter().find(|(o, _)| *o == main).unwrap().1.clone();
    let n = p.page(&page).unwrap().node(&copy).unwrap();
    assert_eq!(link(&n, l::INSTANCE), Some(c.id.as_str()));
    assert_eq!(link(&n, l::COMPONENT), None);
    run(&mut p, &page, &a, vec![Op::SetStyles { id: main.clone(), styles: styles(&[("background", "red")]) }]);
    assert_eq!(style(&mut p, &page, &copy, "background").as_deref(), Some("red"));

    // A second component; an instance swaps to it, then is detached.
    let card = run(&mut p, &page, &a, vec![Op::InsertHtml { parent: a.clone(), html: "<section><h2>Card</h2></section>".into(), position: Position::Last }]);
    let card_c = p.create_component(&page, &card.created[0], Some("Card"), USER).unwrap();
    let inst = p.create_instance(&page, &b, &c.id, None, &[], USER).unwrap();
    p.swap_instance(&page, &inst, &card_c.id, USER).unwrap();
    assert_eq!(p.page(&page).unwrap().node(&inst).unwrap().tag, "section");
    p.detach_instance(&page, &inst, USER).unwrap();
    let n = p.page(&page).unwrap().node(&inst).unwrap();
    assert_eq!(link(&n, l::INSTANCE), None);
    assert_eq!(p.instances_of(&card_c.id).unwrap().len(), 0);

    // A Card that holds a Button is fine; a Button inside the Card's main may not hold a Card.
    let nested = p.create_instance(&page, &card.created[0], &c.id, None, &[], USER).unwrap();
    assert!(p.create_instance(&page, &main, &card_c.id, None, &[], USER).is_err(), "Button → Card → Button");
    // A Button change reaches the Card's main and, through it, the Card's instances.
    let card_inst = p.create_instance(&page, &b, &card_c.id, None, &[], USER).unwrap();
    run(&mut p, &page, &a, vec![Op::SetStyles { id: main.clone(), styles: styles(&[("border-radius", "9px")]) }]);
    assert_eq!(style(&mut p, &page, &nested, "border-radius").as_deref(), Some("9px"));
    let deep = mirror(&mut p, &page, &card_inst, &nested);
    assert_eq!(style(&mut p, &page, &deep, "border-radius").as_deref(), Some("9px"));
}

#[test]
fn a_library_publishes_subscribes_and_offers_updates() {
    let Fixture { mut p, page, a, main, _tmp, .. } = fixture();
    let c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    let (path, v1) = p.publish_library().unwrap();
    assert_eq!(v1, 1);
    assert!(p.subscribe_library(&path, USER).is_err(), "not to its own library");

    let other_dir = tempfile::tempdir().unwrap();
    let mut q = Project::create(other_dir.path(), "App").unwrap();
    let lib = q.subscribe_library(&p.dir, USER).unwrap();
    assert_eq!(lib.version, 1);
    let qc = q.component(&c.id).expect("the Button arrived");
    assert_eq!(qc.library.as_ref().unwrap().library, lib.id);
    let qpage = q.pages()[0].id.clone();
    let screen = q.create_frame(&qpage, USER, Some("Screen"), FrameBox { x: 0.0, y: 0.0, w: 300.0, h: 300.0 }).unwrap();
    let inst = q.create_instance(&qpage, &screen, &c.id, None, &[], USER).unwrap();
    assert!(q.library_updates().is_empty());

    // The library changes its Button and adds a Card.
    run(&mut p, &page, &a, vec![Op::SetStyles { id: main.clone(), styles: styles(&[("background", "orange")]) }]);
    let card = run(&mut p, &page, &a, vec![Op::InsertHtml { parent: a.clone(), html: "<section><h2>Card</h2></section>".into(), position: Position::Last }]);
    p.create_component(&page, &card.created[0], Some("Card"), USER).unwrap();
    let (_, v2) = p.publish_library().unwrap();
    assert_eq!(v2, 2);
    let ups = q.library_updates();
    assert_eq!(ups.len(), 1);
    assert_eq!(ups[0].changed, vec!["Button".to_owned()]);
    assert_eq!(ups[0].added, vec!["Card".to_owned()]);
    assert_eq!((ups[0].from, ups[0].to), (1, 2));
    // Nothing moves until the update is accepted.
    assert_eq!(style(&mut q, &qpage, &inst, "background").as_deref(), Some("blue"));
    q.accept_library_update(&lib.id, USER).unwrap();
    assert_eq!(style(&mut q, &qpage, &inst, "background").as_deref(), Some("orange"));
    assert_eq!(q.components().len(), 2);
    assert!(q.library_updates().is_empty());
}

#[test]
fn an_instance_styled_by_hand_becomes_a_variant_and_a_state() {
    let Fixture { mut p, page, b, main, label, .. } = fixture();
    let mut c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    c.props = vec![PropDef { name: "Tone".into(), kind: PropKind::Variant, default: "plain".into(), options: vec!["plain".into(), "danger".into()], targets: vec![] }];
    let c = p.put_component(c, USER).unwrap();
    let inst = p.create_instance(&page, &b, &c.id, None, &[("Tone".into(), "danger".into())], USER).unwrap();
    run(&mut p, &page, &b, vec![Op::SetStyles { id: inst.clone(), styles: styles(&[("background", "crimson"), ("left", "4px")]) }]);
    let c = p.capture_instance(&page, &inst, None, USER).unwrap();
    assert_eq!(c.variants.len(), 1);
    assert_eq!(c.variants[0].when, vec![("Tone".to_owned(), "danger".to_owned())]);
    assert_eq!(c.variants[0].deltas[0].styles, vec![("background".to_owned(), "crimson".to_owned())], "placement is not captured");
    assert_eq!(style(&mut p, &page, &inst, "background").as_deref(), Some("crimson"), "now from the variant");
    // A plain instance stays blue.
    let plain = p.create_instance(&page, &b, &c.id, None, &[], USER).unwrap();
    assert_eq!(style(&mut p, &page, &plain, "background").as_deref(), Some("blue"));
    // Hover captured from an override on the label.
    let ilabel = mirror(&mut p, &page, &plain, &label);
    run(&mut p, &page, &b, vec![Op::SetStyles { id: ilabel.clone(), styles: styles(&[("color", "gold")]) }]);
    let c = p.capture_instance(&page, &plain, Some("hover"), USER).unwrap();
    assert_eq!(c.states[0].state, "hover");
    assert_eq!(style(&mut p, &page, &ilabel, "color"), None, "the override went into the state");
    assert!(p.design_css().contains(&format!("[data-b-src=\"{label}\"]{{color:gold !important}}")));
    assert!(p.capture_instance(&page, &plain, Some("hover"), USER).is_err(), "nothing left to capture");
}

#[test]
fn imported_copies_are_adopted_as_instances_keeping_their_look() {
    let Fixture { mut p, page, a, b, main, label, .. } = fixture();
    let c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    // An importer's copy: same layers, its own label and colour, placed by its own offsets.
    let r = run(
        &mut p,
        &page,
        &b,
        vec![Op::InsertHtml {
            parent: b.clone(),
            html: r#"<div style="background: red; padding: 8px; left: 40px"><p>Pay</p><div><p>*</p></div></div>"#.into(),
            position: Position::Last,
        }],
    );
    let copy = r.created[0].clone();
    let before = p.html(&page, &b, false).unwrap();
    assert_eq!(p.adopt_instance(&page, &copy, &c.id, &[], USER).unwrap(), Adoption::Linked);
    let ilabel = mirror(&mut p, &page, &copy, &label);
    assert_eq!(link(&p.page(&page).unwrap().node(&copy).unwrap(), l::INSTANCE), Some(c.id.as_str()));

    // Linking changes nothing on screen.
    let strip = |h: &str| h.split_whitespace().filter(|w| !w.starts_with("data-b-")).collect::<Vec<_>>().join(" ");
    assert_eq!(strip(&p.html(&page, &b, false).unwrap()), strip(&before));
    assert_eq!(style(&mut p, &page, &copy, "background").as_deref(), Some("red"));
    assert_eq!(text(&mut p, &page, &ilabel), "Pay");

    // It now follows the main where it has no override of its own.
    run(&mut p, &page, &a, vec![Op::SetStyles { id: main.clone(), styles: styles(&[("padding", "12px"), ("background", "green")]) }]);
    assert_eq!(style(&mut p, &page, &copy, "padding").as_deref(), Some("12px"), "the main's change arrives");
    assert_eq!(style(&mut p, &page, &copy, "background").as_deref(), Some("red"), "its own colour stays");
    assert_eq!(style(&mut p, &page, &copy, "left").as_deref(), Some("40px"), "its placement stays");
    assert_eq!(text(&mut p, &page, &ilabel), "Pay");

    // A copy whose layers differ in shape is left alone; so is the main itself.
    let odd = run(&mut p, &page, &b, vec![Op::InsertHtml { parent: b.clone(), html: "<div><p>Pay</p></div>".into(), position: Position::Last }]);
    assert_eq!(p.adopt_instance(&page, &odd.created[0], &c.id, &[], USER).unwrap(), Adoption::Differs(main.clone()));
    assert_eq!(p.adopt_instance(&page, &main, &c.id, &[], USER).unwrap(), Adoption::Unsuitable);
    assert_eq!(p.adopt_instance(&page, &copy, &c.id, &[], USER).unwrap(), Adoption::Unsuitable, "already an instance");
}

#[test]
fn a_copy_with_its_own_content_in_a_slot_is_adopted() {
    let Fixture { mut p, page, a, b, main, icon, .. } = fixture();
    let c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    // Swapped content where the main holds the icon: the trees part at the icon.
    let r = run(&mut p, &page, &b, vec![Op::InsertHtml {
        parent: b.clone(),
        html: r#"<div style="background: blue; padding: 8px"><p>Buy</p><div><p>A</p><p>B</p></div></div>"#.into(),
        position: Position::Last,
    }]);
    let copy = r.created[0].clone();
    assert_eq!(p.adopt_instance(&page, &copy, &c.id, &[], USER).unwrap(), Adoption::Differs(icon.clone()));
    // With the icon a slot, the copy's own content there is kept.
    let link_entry = Entries(vec![("slot".into(), Some("icon".into()))]);
    run(&mut p, &page, &a, vec![Op::SetLink { ids: vec![icon.clone()], link: link_entry }]);
    assert_eq!(p.adopt_instance(&page, &copy, &c.id, &[], USER).unwrap(), Adoption::Linked);
    run(&mut p, &page, &a, vec![Op::SetStyles { id: main.clone(), styles: styles(&[("padding", "20px")]) }]);
    assert_eq!(style(&mut p, &page, &copy, "padding").as_deref(), Some("20px"));
    let html = p.html(&page, &b, false).unwrap();
    assert!(html.contains(">A</p>") && html.contains(">B</p>"), "the slot's own layers stay: {html}");
}

#[test]
fn making_a_layer_a_slot_keeps_what_instances_already_hold_there() {
    let Fixture { mut p, page, a, b, main, icon, .. } = fixture();
    let c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    let inst = p.create_instance(&page, &b, &c.id, None, &[], USER).unwrap();
    let iicon = mirror(&mut p, &page, &inst, &icon);
    assert_eq!(p.page(&page).unwrap().child_ids(Some(&iicon)).len(), 1);
    let link_entry = Entries(vec![("slot".into(), Some("icon".into()))]);
    run(&mut p, &page, &a, vec![Op::SetLink { ids: vec![icon.clone()], link: link_entry }]);
    let kept = p.page(&page).unwrap().child_ids(Some(&iicon));
    assert_eq!(kept.len(), 1, "the instance keeps its icon as slot content");
    assert_eq!(text(&mut p, &page, &kept[0]), "*");
    assert_eq!(link(&p.page(&page).unwrap().node(&iicon).unwrap(), l::SLOT), Some("icon"));
}

#[test]
fn a_variant_copied_from_layers_and_its_instances_follow_the_main() {
    let Fixture { mut p, page, a, b, main, label, .. } = fixture();
    let mut c = p.create_component(&page, &main, Some("Button"), USER).unwrap();
    c.props = vec![PropDef { name: "Size".into(), kind: PropKind::Variant, default: "sm".into(), options: vec!["sm".into(), "lg".into()], targets: vec![] }];
    let c = p.put_component(c, USER).unwrap();
    // The lg variant as Figma lays it out: the same layers, larger and with its own label.
    let lg = run(&mut p, &page, &a, vec![Op::InsertHtml {
        parent: a.clone(),
        html: r#"<div style="background: blue; padding: 16px; left: 200px"><p>Buy now</p><div><p>*</p></div></div>"#.into(),
        position: Position::Last,
    }]).created[0].clone();
    let when = vec![("Size".to_owned(), "lg".to_owned())];
    assert!(p.add_variant_from(&page, &c.id, &lg, &when, USER).unwrap());
    let c = p.component(&c.id).unwrap();
    assert_eq!(c.variants.len(), 1);
    assert!(c.variants[0].deltas.iter().any(|d| d.node == main && d.styles == vec![("padding".to_owned(), "16px".to_owned())]), "{:?}", c.variants);
    assert!(!c.variants[0].deltas.iter().any(|d| d.styles.iter().any(|(k, _)| k == "left")), "placement is not part of a variant");

    // The variant's own layers, and a copy of it elsewhere, become instances with Size = lg.
    assert_eq!(p.adopt_instance(&page, &lg, &c.id, &when, USER).unwrap(), Adoption::Linked);
    let copy = run(&mut p, &page, &b, vec![Op::InsertHtml {
        parent: b.clone(),
        html: r#"<div style="background: blue; padding: 16px"><p>Buy now</p><div><p>*</p></div></div>"#.into(),
        position: Position::Last,
    }]).created[0].clone();
    assert_eq!(p.adopt_instance(&page, &copy, &c.id, &when, USER).unwrap(), Adoption::Linked);
    let node = p.page(&page).unwrap().node(&copy).unwrap();
    assert_eq!(link(&node, "prop:Size"), Some("lg"));
    assert!(link(&node, l::OV).is_none(), "a plain copy of the variant has no overrides");

    // A change to the main reaches both; the variant's own padding and label stay.
    run(&mut p, &page, &a, vec![Op::SetStyles { id: main.clone(), styles: styles(&[("background", "green")]) }]);
    assert_eq!(style(&mut p, &page, &copy, "background").as_deref(), Some("green"));
    assert_eq!(style(&mut p, &page, &copy, "padding").as_deref(), Some("16px"));
    let clabel = mirror(&mut p, &page, &copy, &label);
    assert_eq!(text(&mut p, &page, &clabel), "Buy now");
}

#[test]
fn agent_native_slots_override_push_variant_matrix_and_real_code() {
    let Fixture { mut p, page, a, b, main, label, icon, _tmp } = fixture();
    let c = p.create_component(&page, &main, Some("PlantCard"), USER).unwrap();

    // Mark the container child (`icon`) as a named slot and reject invalid slot names.
    let err = p.set_component_slot(&page, &icon, Some("bad slot!"), USER).unwrap_err().to_string();
    assert!(err.contains("slot"), "unexpected error: {err}");
    let (cid, slots) = p.set_component_slot(&page, &icon, Some("media"), USER).unwrap();
    assert_eq!(cid, c.id);
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0].name, "media");
    assert_eq!(slots[0].id, icon);

    // Add a text prop + a variant prop and create two instances.
    let mut c = p.component(&c.id).unwrap();
    c.props.push(PropDef {
        name: "title".into(),
        kind: PropKind::Text,
        default: "Monstera".into(),
        options: vec![],
        targets: vec![label.clone()],
    });
    c.props.push(PropDef {
        name: "variant".into(),
        kind: PropKind::Variant,
        default: "card".into(),
        options: vec!["card".into(), "tile".into()],
        targets: vec![],
    });
    c.variants.push(Variant {
        when: vec![("variant".into(), "tile".into())],
        deltas: vec![Delta {
            node: main.clone(),
            styles: vec![("border-radius".into(), "24px".into())],
            text: None,
            hidden: None,
        }],
    });
    p.put_component(c.clone(), USER).unwrap();

    let inst1 = p.create_instance(&page, &b, &c.id, None, &[], USER).unwrap();
    let inst2 = p.create_instance(&page, &b, &c.id, None, &[], USER).unwrap();

    // Override style on inst1 and push overrides to main: inst2 should pick up the pushed style.
    run(&mut p, &page, &b, vec![Op::SetStyles { id: inst1.clone(), styles: styles(&[("padding", "20px")]) }]);
    let pushed = p.push_instance_overrides(&page, &inst1, USER).unwrap();
    assert!(pushed.contains(&main));
    assert_eq!(style(&mut p, &page, &main, "padding").as_deref(), Some("20px"));
    assert_eq!(style(&mut p, &page, &inst2, "padding").as_deref(), Some("20px"));
    assert!(link(&p.page(&page).unwrap().node(&inst1).unwrap(), l::OV).is_none());

    // Generate a Variant Matrix showcase frame for the component.
    let (matrix_frame, instances) = p.create_variant_matrix(&page, &c.id, 1000.0, 0.0, USER).unwrap();
    assert!(p.page(&page).unwrap().node(&matrix_frame).is_some());
    assert_eq!(instances.len(), 2);

    // Project::code emits a real component definition on the main and JSX usage on instances.
    let main_code = p.code(&page, &main, beryl_core::codegen::Format::Tailwind).unwrap();
    assert!(main_code.contains("export interface PlantCardProps"), "{main_code}");
    assert!(main_code.contains("media?: React.ReactNode"), "{main_code}");
    assert!(main_code.contains("export function PlantCard"), "{main_code}");

    p.set_instance_props(
        &page,
        &inst2,
        &[("variant".into(), Some("tile".into())), ("title".into(), Some("Ficus".into()))],
        None,
        USER,
    )
    .unwrap();
    let inst_code = p.code(&page, &inst2, beryl_core::codegen::Format::Tailwind).unwrap();
    assert!(inst_code.contains("<PlantCard"), "{inst_code}");
    assert!(inst_code.contains("variant=\"tile\""), "{inst_code}");
    assert!(inst_code.contains("title=\"Ficus\""), "{inst_code}");

    // Repo prop mapping maps string unions to Variant, boolean to Boolean, ReactNode to slots, etc.
    let mapped = beryl_core::components::map_repo_props(&[
        beryl_core::repo::RepoProp { name: "size".into(), ty: "\"sm\" | \"md\" | \"lg\"".into(), optional: true, default: Some("\"md\"".into()) },
        beryl_core::repo::RepoProp { name: "disabled".into(), ty: "boolean".into(), optional: true, default: Some("false".into()) },
        beryl_core::repo::RepoProp { name: "icon".into(), ty: "React.ReactNode".into(), optional: true, default: None },
        beryl_core::repo::RepoProp { name: "label".into(), ty: "string".into(), optional: true, default: Some("\"Save\"".into()) },
    ]);
    assert_eq!(mapped.variants, vec![("size".into(), vec!["sm".into(), "md".into(), "lg".into()], "md".into())]);
    assert_eq!(mapped.booleans, vec![("disabled".into(), "false".into())]);
    assert_eq!(mapped.texts, vec![("label".into(), "Save".into())]);
    assert_eq!(mapped.slots, vec!["icon".to_owned()]);
    let _ = a;
}

/// Pushing text edited on a text property's layer makes it the property's default, so the other
/// instances show it (the default would otherwise win on every instance); a second slot can't
/// take a name the component already uses.
#[test]
fn pushed_text_reaches_every_instance_and_slot_names_stay_unique() {
    let Fixture { mut p, page, a, b, main, label, icon, .. } = fixture();
    let c = p.create_component(&page, &main, Some("Chip"), USER).unwrap();
    let mut c = p.component(&c.id).unwrap();
    c.props.push(PropDef { name: "Label".into(), kind: PropKind::Text, default: "Buy".into(), options: vec![], targets: vec![label.clone()] });
    p.put_component(c.clone(), USER).unwrap();
    let one = p.create_instance(&page, &b, &c.id, None, &[], USER).unwrap();
    let two = p.create_instance(&page, &b, &c.id, None, &[], USER).unwrap();

    let one_label = mirror(&mut p, &page, &one, &label);
    run(&mut p, &page, &b, vec![Op::SetText { id: one_label, text: Some("Order".into()), runs: None }]);
    p.push_instance_overrides(&page, &one, USER).unwrap();
    assert_eq!(p.component(&c.id).unwrap().props[0].default, "Order");
    let two_label = mirror(&mut p, &page, &two, &label);
    assert_eq!(text(&mut p, &page, &two_label), "Order", "a sibling instance shows the pushed text");
    assert!(p.push_instance_overrides(&page, &one, USER).is_err(), "nothing left to push");

    // Slots: one name per component; renaming a slot to its own name is fine.
    p.set_component_slot(&page, &icon, Some("media"), USER).unwrap();
    p.set_component_slot(&page, &icon, Some("Media"), USER).unwrap();
    let extra = run(&mut p, &page, &a, vec![Op::InsertHtml { parent: main.clone(), html: "<div><p>a</p><p>b</p></div>".into(), position: Position::Last }]).created[0].clone();
    let err = p.set_component_slot(&page, &extra, Some("media"), USER).unwrap_err().to_string();
    assert!(err.contains("already has a slot named"), "{err}");
    p.set_component_slot(&page, &extra, Some("actions"), USER).unwrap();
    assert!(p.set_component_slot(&page, &label, Some("title"), USER).is_err(), "a text layer is not a slot");
    assert!(p.set_component_slot(&page, &main, Some("root"), USER).is_err(), "the root is not a slot");
}
