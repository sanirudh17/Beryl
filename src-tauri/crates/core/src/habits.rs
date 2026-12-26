// SPDX-License-Identifier: AGPL-3.0-only
//! Rules learned from what the user changes by hand (D-269). The same change made to three
//! layers, at more than one moment, is proposed as a rule; the user approves it or not, and an
//! agent only ever sees approved ones.

use serde::{Deserialize, Serialize};

use crate::memory::{Rule, RuleStatus};
use crate::ops::Op;
use crate::project::Project;
use crate::store::now_ms;

/// Choices of style, not of layout: a rule about these holds beyond the one layer.
const TASTE: &[(&str, &str)] = &[
    ("font-family", "the font"),
    ("font-weight", "font weight"),
    ("font-size", "font size"),
    ("letter-spacing", "letter spacing"),
    ("line-height", "line height"),
    ("text-transform", "text case"),
    ("border-radius", "corner radius"),
    ("box-shadow", "shadow"),
    ("color", "text colour"),
    ("background-color", "fill"),
    ("background", "fill"),
    ("gap", "gap"),
    ("padding", "padding"),
];
const LAYERS: usize = 3;
/// Edits closer together than this are one moment (a selection of many, one drag).
const MOMENT_MS: i64 = 4000;
const KEPT: usize = 200;
const NOTE: &str = "habits";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Change {
    id: String,
    prop: String,
    from: String,
    to: String,
    at: i64,
}

impl Project {
    /// Notes the user's style changes, before `ops` are written. True when a rule was proposed.
    pub fn learn(&mut self, page_id: &str, ops: &[Op], origin: &str) -> bool {
        if !origin.starts_with("user:") {
            return false;
        }
        let mut new: Vec<Change> = vec![];
        {
            let Ok(pg) = self.page(page_id) else { return false };
            for op in ops {
                let Op::SetStyles { id, styles } = op else { continue };
                let Some(n) = pg.node(id) else { continue };
                for (prop, to) in &styles.0 {
                    let (Some(to), Some((_, from))) = (to, n.style.iter().find(|(p, _)| p == prop)) else { continue };
                    if from.trim() != to.trim() && to.len() < 80 && from.len() < 80 && TASTE.iter().any(|t| t.0 == prop.as_str()) {
                        new.push(Change { id: id.clone(), prop: prop.clone(), from: from.trim().into(), to: to.trim().into(), at: now_ms() });
                    }
                }
            }
        }
        if new.is_empty() {
            return false;
        }
        let mut all: Vec<Change> = self.note(NOTE).ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut touched = vec![];
        for mut c in new {
            // Trying values on one layer is one change, from where it began.
            if let Some(i) = all.iter().position(|o| o.id == c.id && o.prop == c.prop && o.to == c.from) {
                c.from = all.remove(i).from;
            }
            all.retain(|o| !(o.id == c.id && o.prop == c.prop && o.from == c.from));
            if c.from != c.to {
                touched.push((c.prop.clone(), c.from.clone(), c.to.clone()));
                all.push(c);
            }
        }
        let extra = all.len().saturating_sub(KEPT);
        all.drain(..extra);
        let mut proposed = false;
        touched.sort();
        touched.dedup();
        for (prop, from, to) in touched {
            let same: Vec<&Change> = all.iter().filter(|c| c.prop == prop && c.from == from && c.to == to).collect();
            let moments = same.iter().any(|c| same.iter().any(|o| (o.at - c.at).abs() > MOMENT_MS));
            if same.len() < LAYERS || !moments {
                continue;
            }
            let what = TASTE.iter().find(|t| t.0 == prop).map_or(prop.as_str(), |t| t.1);
            let r = Rule {
                id: format!("r-{:x}", crate::memory::fnv(&format!("{prop}|{from}|{to}"))),
                text: format!("Use {what} {to}, not {from}."),
                why: Some(format!("You made this change on {} layers.", same.len())),
                status: RuleStatus::Proposed,
                source: "edits".into(),
                evidence: Vec::new(),
                count: same.len() as u32,
                at: now_ms(),
            };
            // Asked once: a rule turned down, or approved, is not asked again.
            if !self.rules().iter().any(|o| o.id == r.id) && self.put_entry("rules", &r.id.clone(), &r, "system:habits").is_ok() {
                proposed = true;
            }
        }
        let _ = serde_json::to_string(&all).map(|s| self.set_note(NOTE, &s));
        proposed
    }

    #[cfg(test)]
    fn age_habits(&self) {
        let mut all: Vec<Change> = serde_json::from_str(&self.note(NOTE).unwrap().unwrap()).unwrap();
        all.iter_mut().for_each(|c| c.at -= 60_000);
        self.set_note(NOTE, &serde_json::to_string(&all).unwrap()).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FrameBox;
    use crate::ops::{Entries, OpsRequest, Position};

    #[test]
    fn the_same_change_three_times_becomes_a_proposal_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "H").unwrap();
        let page = p.pages()[0].id.clone();
        let f = p.create_frame(&page, "user:local", None, FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
        let html = r#"<div style="border-radius: 16px; width: 10px">a</div>"#.repeat(5);
        let r = p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::InsertHtml { parent: f.clone(), html, position: Position::Last }], mutation_id: None }, "agent:a").unwrap();
        let ids = r.created;
        let set = |p: &mut Project, id: &str, prop: &str, v: &str, who: &str| {
            let ops = vec![Op::SetStyles { id: id.into(), styles: Entries(vec![(prop.into(), Some(v.into()))]) }];
            let said = p.learn(&page, &ops, who);
            p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops, mutation_id: None }, who).unwrap();
            said
        };
        // Trying 12 on the way to 8 counts as 16 to 8. An agent's change counts for nothing.
        assert!(!set(&mut p, &ids[0], "border-radius", "12px", "user:local"));
        assert!(!set(&mut p, &ids[0], "border-radius", "8px", "user:local"));
        assert!(!set(&mut p, &ids[4], "border-radius", "8px", "agent:a"));
        assert!(!set(&mut p, &ids[1], "border-radius", "8px", "user:local"));
        p.age_habits();
        assert!(set(&mut p, &ids[2], "border-radius", "8px", "user:local"));
        let rules = p.rules();
        assert_eq!((rules.len(), rules[0].text.as_str(), rules[0].status), (1, "Use corner radius 8px, not 16px.", RuleStatus::Proposed));
        p.set_rule_status(&rules[0].id, RuleStatus::Dismissed, None, "user:local").unwrap();
        assert!(!set(&mut p, &ids[3], "border-radius", "8px", "user:local"), "turned down once, not asked again");
        for id in ids.iter().take(3) {
            assert!(!set(&mut p, id, "width", "99px", "user:local"), "a layout change is no habit");
            p.age_habits();
        }
    }
}
