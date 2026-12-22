// SPDX-License-Identifier: AGPL-3.0-only
//! Drafts (D-247): an agent works on a copy of a page, and the user applies or discards it. The
//! copy keeps every layer's id, so a draft is compared and merged layer by layer against the page
//! as it was when the draft began: what only one side changed is taken, and what both changed
//! differently is a conflict the user decides, layer by layer.
//!
//! A draft is an ordinary page plus an entry in the project's `drafts` map; every tool works on
//! it unchanged.

use crate::history::{self, Group, Snapshot};
use crate::model::FrameBox;
use crate::project::{Project, ProjectError, Result};
use crate::page::author_of;
use crate::store::now_ms;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub id: String,
    /// The draft's own page.
    pub page: String,
    /// The page it is a draft of.
    pub of: String,
    /// `agent:<name>` or `user:local`.
    pub by: String,
    /// The draft page's first checkpoint: the page as it was when the draft began.
    pub base: String,
    /// What it tries, in the agent's words.
    #[serde(default)]
    pub note: Option<String>,
    #[specta(type = f64)]
    pub created: i64,
}

/// A layer the draft and the page both changed, differently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DraftConflict {
    pub id: String,
    pub name: String,
    /// The frame it is in.
    pub frame: Option<String>,
    /// The fields both changed; empty when one side deleted the layer.
    pub fields: Vec<String>,
    /// `page` or `draft` when that side deleted it.
    pub deleted_in: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub draft: Draft,
    /// Every layer the draft changed since it began.
    pub changes: Vec<DraftChange>,
    /// Frames the draft added, removed or changed something in.
    pub frames: Vec<DraftFrame>,
    pub conflicts: Vec<DraftConflict>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DraftFrame {
    pub id: String,
    pub name: String,
    /// Its box on the page as it is now, and in the draft; missing where it is not there.
    pub page: Option<FrameBox>,
    pub draft: Option<FrameBox>,
    pub changes: u32,
}

/// One layer the draft changed, named as the layers panel names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DraftChange {
    pub id: String,
    pub name: String,
    pub frame: Option<String>,
    pub group: Group,
    pub fields: Vec<String>,
}

/// What an applied draft did: the page's checkpoints around it (Revert, change review).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub page: String,
    pub before: String,
    pub after: String,
    pub changed: u32,
}

impl Project {
    /// The open drafts, oldest first. One whose page or original is gone is no draft.
    pub fn drafts(&self) -> Vec<Draft> {
        let pages: HashSet<String> = self.pages().into_iter().map(|p| p.id).collect();
        let mut v: Vec<Draft> = self.entries::<Draft>("drafts").unwrap_or_default();
        v.retain(|d| pages.contains(&d.page) && pages.contains(&d.of));
        v.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
        v
    }

    /// A draft by its id or its page's id.
    pub fn draft(&self, key: &str) -> Result<Draft> {
        self.drafts().into_iter().find(|d| d.id == key || d.page == key).ok_or_else(|| ProjectError::Invalid(format!("no draft {key}")))
    }

    /// Copies a page, ids and all, for `origin` to work on.
    pub fn start_draft(&mut self, of: &str, note: Option<&str>, origin: &str) -> Result<Draft> {
        if let Some(d) = self.drafts().into_iter().find(|d| d.page == of) {
            return Err(ProjectError::Invalid(format!("page {of} is already draft {}", d.id)));
        }
        let source = self.pages().into_iter().find(|p| p.id == of).ok_or_else(|| ProjectError::NoPage(of.into()))?;
        let taken: Vec<String> = self.pages().into_iter().map(|p| p.name).collect();
        let base_name = format!("{} draft", source.name);
        let mut name = base_name.clone();
        let mut n = 2;
        while taken.contains(&name) {
            name = format!("{base_name} {n}");
            n += 1;
        }
        let snap = self.page(of)?.snapshot();
        let page = self.create_page(&name)?;
        // `system:` so the copy itself is nobody's undo step.
        let ch = history::restore(self.page(&page.id)?, &snap, "system:draft");
        self.after_write(&page.id, &ch, "system:draft")?;
        let base = self.checkpoint(&page.id, "draft", Some("Draft started"), Some(origin))?.id;
        let d = Draft {
            id: format!("d{}", crate::id::new_id()),
            page: page.id,
            of: of.to_owned(),
            by: author_of(origin).to_owned(),
            base,
            note: note.map(str::trim).filter(|n| !n.is_empty()).map(|n| n.chars().take(400).collect()),
            created: now_ms(),
        };
        self.put_entry("drafts", &d.id.clone(), &d, origin)?;
        Ok(d)
    }

    fn draft_sides(&mut self, d: &Draft) -> Result<(Snapshot, Snapshot, Snapshot)> {
        let (_, base) = self.snapshot_at(&d.base)?;
        Ok((base, self.page(&d.page)?.snapshot(), self.page(&d.of)?.snapshot()))
    }

    /// What the draft changed, and where the page changed too.
    pub fn compare_draft(&mut self, key: &str) -> Result<Comparison> {
        let d = self.draft(key)?;
        let (base, draft, page) = self.draft_sides(&d)?;
        let changes = history::diff(&base, &draft);
        let conflicts = history::conflicts(&base, &draft, &page);
        let root = |id: &str| -> Option<String> {
            let n = draft.get(id).or_else(|| base.get(id))?;
            if n.frame.is_some() { Some(id.to_owned()) } else { n.root.clone() }
        };
        let mut frames: Vec<DraftFrame> = Vec::new();
        for c in &changes {
            let Some(f) = root(&c.id) else { continue };
            if let Some(x) = frames.iter_mut().find(|x| x.id == f) {
                x.changes += 1;
                continue;
            }
            let name = draft.get(&f).or_else(|| base.get(&f)).and_then(|n| n.name.clone()).unwrap_or_else(|| "Frame".into());
            frames.push(DraftFrame { page: page.get(&f).and_then(|n| n.frame), draft: draft.get(&f).and_then(|n| n.frame), id: f, name, changes: 1 });
        }
        let named = |id: &str| {
            let n = draft.get(id).or_else(|| page.get(id)).or_else(|| base.get(id));
            n.map(|n| n.name.clone().unwrap_or_else(|| {
                let t = crate::components::text_of(n).split_whitespace().collect::<Vec<_>>().join(" ");
                if t.is_empty() { format!("<{}>", n.tag) } else { t.chars().take(90).collect() }
            })).unwrap_or_else(|| id.to_owned())
        };
        let conflicts = conflicts
            .into_iter()
            .map(|(id, fields, deleted_in)| DraftConflict { name: named(&id), frame: root(&id), id, fields, deleted_in: deleted_in.map(str::to_owned) })
            .collect();
        let changes = changes.into_iter().map(|c| DraftChange { name: named(&c.id), frame: root(&c.id), id: c.id, group: c.group, fields: c.fields }).collect();
        Ok(Comparison { draft: d, changes, frames, conflicts })
    }

    /// Merges a draft into its page as one step, then removes it. `take_draft` names the
    /// conflicting layers where the draft wins; `keep_page` those where the page does. A conflict
    /// in neither list stops the merge before anything is written.
    pub fn apply_draft(&mut self, key: &str, take_draft: &[String], keep_page: &[String], origin: &str) -> Result<Applied> {
        let d = self.draft(key)?;
        let (base, draft, page) = self.draft_sides(&d)?;
        let conflicts = history::conflicts(&base, &draft, &page);
        let open: Vec<&String> = conflicts.iter().map(|(id, _, _)| id).filter(|id| !take_draft.contains(id) && !keep_page.contains(id)).collect();
        if !open.is_empty() {
            return Err(ProjectError::Invalid(format!("the page changed too in {} of the draft's layers; choose for each: {}", open.len(), open.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))));
        }
        let changed = history::diff(&base, &draft).len() as u32;
        let before = self.checkpoint(&d.of, "draft", Some("Before draft"), Some(origin))?.id;
        let take: HashSet<&str> = take_draft.iter().map(String::as_str).collect();
        let ch = history::merge_draft(self.page(&d.of)?, &base, &draft, &take, origin);
        self.after_write(&d.of, &ch, origin)?;
        // What was made on the draft page now lives on the page itself.
        for mut c in self.components().into_iter().filter(|c| c.page == d.page) {
            c.page = d.of.clone();
            self.put_entry("components", &c.id.clone(), &c, origin)?;
        }
        for mut c in self.comments().into_iter().filter(|c| c.page == d.page) {
            c.page = d.of.clone();
            self.put_entry("comments", &c.id.clone(), &c, origin)?;
        }
        let after = self.checkpoint(&d.of, "draft", Some("Draft applied"), Some(origin))?.id;
        self.drop_draft(&d, origin)?;
        Ok(Applied { page: d.of, before, after, changed })
    }

    /// Removes a draft and its page; the original never changed.
    pub fn discard_draft(&mut self, key: &str, origin: &str) -> Result<Draft> {
        let d = self.draft(key)?;
        for c in self.components().into_iter().filter(|c| c.page == d.page) {
            self.remove_component(&c.id, origin)?;
        }
        for c in self.comments().into_iter().filter(|c| c.page == d.page) {
            self.remove_comment(&c.id, origin)?;
        }
        self.drop_draft(&d, origin)?;
        Ok(d)
    }

    fn drop_draft(&mut self, d: &Draft, origin: &str) -> Result<()> {
        self.remove_entry("drafts", &d.id, origin)?;
        self.delete_page(&d.page)
    }

    /// The draft `client` has open for this page, if any (its newest).
    pub fn draft_of(&self, page: &str, author: &str) -> Option<Draft> {
        self.drafts().into_iter().rev().find(|d| d.of == page && d.by == author)
    }
}
