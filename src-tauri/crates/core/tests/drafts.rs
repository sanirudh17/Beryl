// SPDX-License-Identifier: AGPL-3.0-only
//! 0.4.0: comments agents claim (D-245), token modes and renaming (D-246), drafts (D-247).

use beryl_core::design::{Token, TokenKind};
use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, Op, OpsRequest, Position};
use beryl_core::project::Project;
use beryl_core::review::{Anchor, Comment};

const USER: &str = "user:local";
const AGENT: &str = "agent:codex";

fn run(p: &mut Project, page: &str, frame: &str, ops: Vec<Op>, by: &str) -> Vec<String> {
    p.apply_ops(page, &OpsRequest { frame: frame.into(), rev: None, ops, mutation_id: None }, by).unwrap().created
}
fn style(id: &str, k: &str, v: &str) -> Op {
    Op::SetStyles { id: id.into(), styles: Entries(vec![(k.into(), Some(v.into()))]) }
}
fn get(p: &mut Project, page: &str, id: &str, k: &str) -> Option<String> {
    p.page(page).unwrap().node(id)?.style.into_iter().find(|(x, _)| x == k).map(|(_, v)| v)
}

/// A page with one frame holding a card (two paragraphs) and a footer.
fn setup(p: &mut Project) -> (String, String, Vec<String>) {
    let page = p.pages()[0].id.clone();
    let f = p.create_frame(&page, USER, Some("Home"), FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 400.0 }).unwrap();
    let html = r#"<div style="color:#111111;padding:8px"><p>One</p><p>Two</p></div><footer style="color:#222222">End</footer>"#;
    let made = run(p, &page, &f, vec![Op::InsertHtml { parent: f.clone(), html: html.into(), position: Position::Last }], USER);
    let pg = p.page(&page).unwrap();
    let mut top = pg.child_ids(Some(&f));
    let mut ids = pg.child_ids(Some(&top[0]));
    assert!(made.len() >= 4);
    let foot = top.pop().unwrap();
    let card = top.pop().unwrap();
    ids.insert(0, card);
    ids.push(foot);
    (page, f, ids)
}

fn new() -> (tempfile::TempDir, Project) {
    let t = tempfile::tempdir().unwrap();
    let p = Project::create(t.path(), "P").unwrap();
    (t, p)
}

#[test]
fn a_draft_merges_what_each_side_changed() {
    let (_t, mut p) = new();
    let (page, f, ids) = setup(&mut p);
    let [card, one, two, foot] = &ids[..] else { panic!("{ids:?}") };
    let d = p.start_draft(&page, Some("Bolder"), AGENT).unwrap();
    assert_eq!(p.pages().last().unwrap().name, format!("{} draft", p.pages()[0].name));
    assert!(p.start_draft(&d.page, None, AGENT).is_err(), "no draft of a draft");
    // The draft: a colour, a new layer, a deletion.
    let made = run(&mut p, &d.page, &f, vec![style(card, "color", "#ff0000"), Op::InsertHtml { parent: f.clone(), html: "<h1>New</h1>".into(), position: Position::Last }, Op::Delete { ids: vec![two.clone()] }], AGENT);
    assert_eq!(get(&mut p, &page, card, "color").as_deref(), Some("#111111"), "the page is untouched");
    // Meanwhile the user changes another field of the same layer, and another layer.
    run(&mut p, &page, &f, vec![style(card, "padding", "20px"), style(foot, "color", "#333333")], USER);
    let c = p.compare_draft(&d.id).unwrap();
    assert!(c.conflicts.is_empty(), "{:?}", c.conflicts);
    assert_eq!(c.frames.len(), 1);
    let a = p.apply_draft(&d.id, &[], &[], USER).unwrap();
    assert_eq!(get(&mut p, &page, card, "color").as_deref(), Some("#ff0000"));
    assert_eq!(get(&mut p, &page, card, "padding").as_deref(), Some("20px"));
    assert_eq!(get(&mut p, &page, foot, "color").as_deref(), Some("#333333"));
    let pg = p.page(&page).unwrap();
    assert!(pg.exists(&made[0]) && pg.exists(one) && !pg.exists(two));
    assert!(p.drafts().is_empty() && p.pages().len() == 1, "the draft page is gone");
    // One revert takes the whole draft back and keeps the user's edits.
    p.revert(&a.before, &a.after).unwrap();
    assert_eq!(get(&mut p, &page, card, "color").as_deref(), Some("#111111"));
    assert_eq!(get(&mut p, &page, card, "padding").as_deref(), Some("20px"));
    assert!(p.page(&page).unwrap().exists(two));
}

#[test]
fn a_conflict_waits_for_a_choice_and_each_choice_holds() {
    for take in [false, true] {
        let (_t, mut p) = new();
        let (page, f, ids) = setup(&mut p);
        let (card, foot) = (&ids[0], &ids[3]);
        let d = p.start_draft(&page, None, AGENT).unwrap();
        run(&mut p, &d.page, &f, vec![style(card, "color", "#ff0000"), style(card, "gap", "4px"), Op::Delete { ids: vec![foot.clone()] }], AGENT);
        run(&mut p, &page, &f, vec![style(card, "color", "#00ff00"), style(card, "margin", "2px"), style(foot, "color", "#444444")], USER);
        let c = p.compare_draft(&d.page).unwrap();
        let mut got: Vec<_> = c.conflicts.iter().map(|c| (c.id.clone(), c.fields.clone(), c.deleted_in.clone())).collect();
        got.sort();
        let mut want = vec![(card.clone(), vec!["style.color".to_owned()], None), (foot.clone(), vec![], Some("draft".to_owned()))];
        want.sort();
        assert_eq!(got, want);
        assert!(p.apply_draft(&d.id, &[], &[], USER).is_err());
        assert_eq!(p.drafts().len(), 1, "a refused merge changes nothing");
        let all = vec![card.clone(), foot.clone()];
        let (t, k) = if take { (all, vec![]) } else { (vec![], all) };
        p.apply_draft(&d.id, &t, &k, USER).unwrap();
        assert_eq!(get(&mut p, &page, card, "color").as_deref(), Some(if take { "#ff0000" } else { "#00ff00" }));
        assert_eq!(get(&mut p, &page, card, "gap").as_deref(), Some("4px"), "what only the draft changed is taken");
        assert_eq!(get(&mut p, &page, card, "margin").as_deref(), Some("2px"), "what only the page changed stays");
        assert_eq!(p.page(&page).unwrap().exists(foot), !take);
    }
}

#[test]
fn a_layer_the_page_deleted_comes_back_only_when_the_draft_wins() {
    for take in [false, true] {
        let (_t, mut p) = new();
        let (page, f, ids) = setup(&mut p);
        let (card, one) = (&ids[0], &ids[1]);
        let d = p.start_draft(&page, None, AGENT).unwrap();
        run(&mut p, &d.page, &f, vec![style(one, "color", "#ff0000")], AGENT);
        run(&mut p, &page, &f, vec![Op::Delete { ids: vec![card.clone()] }], USER);
        let c = p.compare_draft(&d.id).unwrap();
        assert_eq!(c.conflicts.len(), 1);
        assert_eq!((c.conflicts[0].id.as_str(), c.conflicts[0].deleted_in.as_deref()), (card.as_str(), Some("page")));
        let ids = [card.clone()];
        let (t, k): (&[String], &[String]) = if take { (&ids, &[]) } else { (&[], &ids) };
        p.apply_draft(&d.id, t, k, USER).unwrap();
        let pg = p.page(&page).unwrap();
        assert_eq!((pg.exists(card), pg.exists(one)), (take, take));
        if take {
            assert_eq!(get(&mut p, &page, one, "color").as_deref(), Some("#ff0000"));
        }
    }
}

#[test]
fn a_discarded_draft_leaves_the_page_alone_and_drafts_survive_a_restart() {
    let (_t, mut p) = new();
    let (page, f, ids) = setup(&mut p);
    let d = p.start_draft(&page, None, AGENT).unwrap();
    run(&mut p, &d.page, &f, vec![style(&ids[0], "color", "#ff0000")], AGENT);
    let dir = p.dir.clone();
    drop(p);
    let mut p = Project::open(&dir).unwrap();
    assert_eq!(p.draft_of(&page, AGENT).unwrap().id, d.id);
    assert_eq!(p.compare_draft(&d.id).unwrap().changes.len(), 1);
    p.discard_draft(&d.id, USER).unwrap();
    assert_eq!(p.pages().len(), 1);
    assert_eq!(get(&mut p, &page, &ids[0], "color").as_deref(), Some("#111111"));
}

#[test]
fn renaming_a_token_follows_it_everywhere_and_modes_reach_frames() {
    let (_t, mut p) = new();
    let (page, f, ids) = setup(&mut p);
    let tok = |n: &str, v: &str| Token { name: n.into(), kind: TokenKind::Color, light: v.into(), ..Token::default() };
    let mut ink = tok("ink", "#111111");
    ink.modes.insert("high-contrast".into(), "#000000".into());
    p.put_token(ink, None, USER).unwrap();
    p.put_token(tok("ink-soft", "#777777"), None, USER).unwrap();
    p.put_token(tok("label", "var(--ink)"), None, USER).unwrap();
    assert_eq!(p.modes()[0].name, "High contrast", "a value in a new mode adds the mode");
    run(&mut p, &page, &f, vec![style(&ids[0], "border", "1px solid var(--ink)"), style(&ids[3], "color", "var(--ink-soft)")], USER);
    let set = |p: &mut Project, v: &str| p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::SetLink { ids: vec![f.clone()], link: Entries(vec![("theme".into(), Some(v.into()))]) }], mutation_id: None }, USER);
    assert!(set(&mut p, "nope").unwrap_err().to_string().contains("high-contrast"));
    set(&mut p, "high-contrast").unwrap();
    assert!(p.tokens_css().contains("[data-b-theme=\"high-contrast\"]{--ink:#000000;}"));

    let mut t = p.tokens().into_iter().find(|t| t.name == "ink").unwrap();
    t.name = "ink-soft".into();
    assert!(p.put_token(t.clone(), Some("ink"), USER).is_err(), "not over another token");
    t.name = "text".into();
    p.put_token(t, Some("ink"), USER).unwrap();
    let border = get(&mut p, &page, &ids[0], "border").unwrap_or_else(|| p.html(&page, &f, true).unwrap());
    assert!(border.contains("var(--text)"), "{border}");
    assert_eq!(get(&mut p, &page, &ids[3], "color").as_deref(), Some("var(--ink-soft)"));
    let label = p.tokens().into_iter().find(|t| t.name == "label").unwrap();
    assert_eq!(label.light, "var(--text)");

    p.remove_mode("high-contrast", USER).unwrap();
    assert!(p.tokens().iter().all(|t| t.modes.is_empty()));
    assert!(p.page(&page).unwrap().node(&f).unwrap().link.iter().all(|(k, _)| k != "theme"));
}

#[test]
fn one_agent_claims_a_comment_and_its_work_can_be_reverted() {
    let (_t, mut p) = new();
    let (page, f, ids) = setup(&mut p);
    let c = Comment {
        id: "c1".into(),
        page: page.clone(),
        anchor: Anchor { kind: "node".into(), frame: f.clone(), node: Some(ids[0].clone()), ..Default::default() },
        kind: "comment".into(),
        text: "Red".into(),
        author: USER.into(),
        status: "queued".into(),
        to: Some("any".into()),
        ..Default::default()
    };
    p.put_comment(c, USER).unwrap();
    let c = p.claim_comment("c1", "codex", AGENT).unwrap();
    assert_eq!((c.status.as_str(), c.agent.as_deref()), ("working", Some("codex")));
    assert!(p.claim_comment("c1", "claude-code", "agent:claude-code").unwrap_err().to_string().contains("codex"));
    assert_eq!(p.claim_comment("c1", "codex", AGENT).unwrap().before, c.before, "claiming twice keeps the start");
    run(&mut p, &page, &f, vec![style(&ids[0], "color", "#ff0000")], AGENT);
    let c = p.reply_comment("c1", "Done".into(), "review", "codex", AGENT).unwrap();
    assert_eq!(c.status, "review");
    p.revert(c.before.as_deref().unwrap(), c.after.as_deref().unwrap()).unwrap();
    assert_eq!(get(&mut p, &page, &ids[0], "color").as_deref(), Some("#111111"));
    // One for a named agent is not for others.
    let mut c = p.comment("c1").unwrap().unwrap();
    c.status = "queued".into();
    c.to = Some("codex".into());
    p.put_comment(c, USER).unwrap();
    assert!(p.claim_comment("c1", "claude-code", "agent:claude-code").is_err());
}
