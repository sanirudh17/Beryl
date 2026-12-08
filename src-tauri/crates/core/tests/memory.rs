// SPDX-License-Identifier: AGPL-3.0-only
//! Design memory in a project (step 10, D-157): the brief, pins, decisions, style guides and
//! rules persist in the project doc, legacy notes move into it, and the distiller reads chats.

use beryl_core::memory::{Pin, RuleStatus, StyleGuide};
use beryl_core::project::Project;

const USER: &str = "user:local";
const AGENT: &str = "agent:claude";

#[test]
fn memory_persists_and_legacy_notes_move_into_the_project_doc() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = {
        let p = Project::create(tmp.path(), "Memory").unwrap();
        // What an older Beryl wrote: per-machine notes.
        p.set_note("guidelines", "Serif headings. Warm greys.").unwrap();
        p.set_note("decisions", "{\"what\":\"Tabs at the bottom\",\"why\":\"thumb reach\",\"by\":\"agent:claude\",\"at\":5}\nnot json\n")
            .unwrap();
        p.dir.clone()
    };
    let mut p = Project::open(&dir).unwrap();
    let guides = p.style_guides();
    assert_eq!(guides.len(), 1);
    assert_eq!(guides[0].name, "Project guidelines");
    assert_eq!(guides[0].text, "Serif headings. Warm greys.");
    let ds = p.decisions();
    assert_eq!(ds.len(), 1);
    assert_eq!(ds[0].what, "Tabs at the bottom");
    assert_eq!(ds[0].why.as_deref(), Some("thumb reach"));
    assert_eq!(p.note("guidelines").unwrap().as_deref(), Some(""), "the notes are cleared once moved");

    p.set_brief("# Brief\n\n## Goals\n\n- A calm tide app\n", AGENT).unwrap();
    assert!(p.set_brief(&"x".repeat(30_000), USER).is_err());
    p.put_pin(
        Pin { id: String::new(), page: "pg".into(), frame: "f1".into(), name: "Home".into(), note: None, by: None, at: 0 },
        USER,
    )
    .unwrap();
    p.save_decision("Serif headings", Some("editorial feel"), USER).unwrap();
    assert!(p.save_decision("  ", None, USER).is_err());
    p.put_style_guide(
        StyleGuide { id: String::new(), name: "Voice".into(), text: "Short.".into(), active: false, updated: 0, by: None },
        USER,
    )
    .unwrap();
    let mine = p.propose_rule("Never use pure black text", None, USER).unwrap();
    assert_eq!(mine.status, RuleStatus::Approved, "the user's own rules apply at once");
    let theirs = p.propose_rule("Use 8px card radius", Some("asked twice"), AGENT).unwrap();
    assert_eq!(theirs.status, RuleStatus::Proposed, "agents only propose");
    assert_eq!(p.propose_rule("never use pure black text", None, AGENT).unwrap().id, mine.id, "no duplicates");
    p.set_rule_status(&theirs.id, RuleStatus::Dismissed, None, USER).unwrap();
    drop(p);

    let p = Project::open(&dir).unwrap();
    assert_eq!(beryl_core::memory::brief_line(&p.brief().text).as_deref(), Some("A calm tide app"));
    assert_eq!(p.brief().by.as_deref(), Some(AGENT));
    assert_eq!(p.pins().len(), 1);
    assert_eq!(p.pins()[0].id, "pin-f1");
    assert_eq!(p.decisions().len(), 2);
    assert_eq!(p.style_guides().len(), 2);
    let rules = p.rules();
    assert_eq!(rules.len(), 2);
    assert!(rules.iter().any(|r| r.status == RuleStatus::Dismissed));
}

#[test]
fn the_distiller_reads_saved_chats_and_does_not_repeat_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Distil").unwrap();
    let thread = |text: &str| format!(r#"{{"v":1,"messages":[{{"role":"user","text":"{text}"}},{{"role":"assistant","text":"ok"}}]}}"#);
    p.put_thread("t1", "One", &thread("Make it lighter. Never use pure black for body text.")).unwrap();
    p.put_thread("t2", "Two", &thread("Again, don't use pure black text anywhere")).unwrap();
    let found = p.distill_rules("system:distiller").unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].status, RuleStatus::Proposed);
    assert_eq!(p.rules().len(), 1);
    assert!(p.distill_rules("system:distiller").unwrap().is_empty(), "a known rule is not proposed again");
}
