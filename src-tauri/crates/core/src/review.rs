// SPDX-License-Identifier: AGPL-3.0-only
//! The review layer (step 11, D-166): comments, notes, questions, drawn annotations and sticky
//! notes, anchored to a layer (by id, so they follow it through edits), a point or a region of a
//! frame. Each carries what it was written about (the context), its status, its replies, and the
//! checkpoints of the agent turn that answered it, so Accept and Revert act on its changes only.
//! Stored in the project document's `comments` map, so they sync like everything else.

use serde::{Deserialize, Serialize};
use specta::Type;

pub const STATUSES: &[&str] = &["open", "queued", "working", "review", "resolved", "reopened"];
pub const KINDS: &[&str] = &["comment", "note", "question", "annotation", "sticky"];
pub const TOOLS: &[&str] = &["pen", "arrow", "box", "marker", "callout"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    /// `node`, `point` or `region`.
    pub kind: String,
    pub frame: String,
    #[serde(default)]
    pub node: Option<String>,
    /// Frame coordinates: the point, or the region's corner and size (a node's box when written).
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub author: String,
    pub text: String,
    pub at: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct Drawing {
    /// pen, arrow, box, marker or callout.
    pub tool: String,
    /// Frame coordinates.
    pub points: Vec<(f64, f64)>,
    #[serde(default)]
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    pub page: String,
    pub anchor: Anchor,
    /// comment, note (an agent explains), question (`ask_user`), annotation, sticky.
    pub kind: String,
    pub text: String,
    /// `user:local`, a collaborator, or `agent:<name>`.
    pub author: String,
    pub status: String,
    #[serde(default)]
    pub replies: Vec<Reply>,
    pub created: f64,
    #[serde(default)]
    pub updated: f64,
    /// Number shown on the pin (and the review PDF/Markdown list).
    #[serde(default)]
    pub number: u32,
    /// The agent it was sent to, and the chat that carries the conversation.
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub thread: Option<String>,
    /// Checkpoints around the agent's work on it (per-comment Accept / Revert).
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    /// Crops of the anchor when written and after the agent's turn (PNG data URLs).
    #[serde(default)]
    pub crop: Option<String>,
    #[serde(default)]
    pub after_crop: Option<String>,
    /// Element path, computed-style summary, text and frame revision when written.
    #[serde(default)]
    pub context: Option<String>,
    /// Kept as a hand-off note (into DESIGN.md, the review export and pull requests).
    #[serde(default)]
    pub handoff: bool,
    #[serde(default)]
    pub drawing: Option<Drawing>,
    /// A question's quick replies, and its answer.
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default)]
    pub answer: Option<String>,
    /// Sticky note colour.
    #[serde(default)]
    pub color: Option<String>,
    /// Set when the anchored layer was deleted: the comment stays, with its crop.
    #[serde(default)]
    pub removed: bool,
}

/// Checks a comment before it is stored.
pub fn check(c: &Comment) -> Result<(), String> {
    let ok_id = |s: &str| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !ok_id(&c.id) {
        return Err(format!("{:?} is not a comment id", c.id));
    }
    if !STATUSES.contains(&c.status.as_str()) {
        return Err(format!("status is one of {}", STATUSES.join(", ")));
    }
    if !KINDS.contains(&c.kind.as_str()) {
        return Err(format!("kind is one of {}", KINDS.join(", ")));
    }
    if !matches!(c.anchor.kind.as_str(), "node" | "point" | "region") {
        return Err("an anchor is a node, a point or a region".into());
    }
    if c.anchor.kind == "node" && c.anchor.node.as_deref().is_none_or(str::is_empty) {
        return Err("a node anchor names its layer".into());
    }
    if c.text.len() > 20_000 || c.replies.iter().any(|r| r.text.len() > 20_000) {
        return Err("a comment holds up to 20,000 characters".into());
    }
    if c.replies.len() > 500 {
        return Err("a thread holds up to 500 replies".into());
    }
    if let Some(d) = &c.drawing {
        if !TOOLS.contains(&d.tool.as_str()) {
            return Err(format!("a drawing tool is one of {}", TOOLS.join(", ")));
        }
        if d.points.is_empty() || d.points.len() > 4000 {
            return Err("a drawing has 1 to 4,000 points".into());
        }
    }
    for img in [&c.crop, &c.after_crop].into_iter().flatten() {
        if !img.starts_with("data:image/png;base64,") && !img.starts_with("data:image/jpeg;base64,") {
            return Err("crops are PNG or JPEG data URLs".into());
        }
        if img.len() > 2_000_000 {
            return Err("a crop is at most 2 MB".into());
        }
    }
    if c.choices.len() > 6 {
        return Err("a question offers up to 6 quick replies".into());
    }
    Ok(())
}

/// The review as Markdown: numbered, with status, anchor, thread and hand-off notes first.
pub fn markdown(project: &str, comments: &[Comment], names: &dyn Fn(&str) -> String) -> String {
    let mut list: Vec<&Comment> = comments.iter().collect();
    list.sort_by_key(|c| c.number);
    let mut out = format!("# Review · {project}\n\n");
    let notes: Vec<&&Comment> = list.iter().filter(|c| c.handoff).collect();
    if !notes.is_empty() {
        out.push_str("## Hand-off notes\n\n");
        for c in notes {
            out.push_str(&format!("- **{}** ({}): {}\n", c.number, names(&target(c)), c.text.replace('\n', " ")));
        }
        out.push('\n');
    }
    out.push_str("## Comments\n\n");
    for c in list {
        out.push_str(&format!("### {}. {} · {}\n\n", c.number, names(&target(c)), c.status));
        out.push_str(&format!("{} — {}\n\n", c.author, c.text));
        if let Some(a) = &c.answer {
            out.push_str(&format!("Answer: {a}\n\n"));
        }
        for r in &c.replies {
            out.push_str(&format!("> **{}**: {}\n", r.author, r.text.replace('\n', "\n> ")));
        }
        if !c.replies.is_empty() {
            out.push('\n');
        }
    }
    out
}

/// The layer a comment points at (or its frame).
pub fn target(c: &Comment) -> String {
    c.anchor.node.clone().unwrap_or_else(|| c.anchor.frame.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c() -> Comment {
        Comment {
            id: "c1".into(),
            page: "p".into(),
            anchor: Anchor { kind: "node".into(), frame: "f".into(), node: Some("n".into()), ..Default::default() },
            kind: "comment".into(),
            text: "Tighter".into(),
            author: "user:local".into(),
            status: "open".into(),
            number: 1,
            ..Default::default()
        }
    }

    #[test]
    fn comments_are_checked() {
        assert!(check(&c()).is_ok());
        assert!(check(&Comment { status: "done".into(), ..c() }).is_err());
        assert!(check(&Comment { anchor: Anchor { kind: "node".into(), frame: "f".into(), ..Default::default() }, ..c() }).is_err());
        assert!(check(&Comment { crop: Some("https://x/y.png".into()), ..c() }).is_err());
        assert!(check(&Comment { drawing: Some(Drawing { tool: "laser".into(), points: vec![(0.0, 0.0)], color: String::new() }), ..c() }).is_err());
    }

    #[test]
    fn markdown_lists_handoff_notes_first() {
        let a = Comment { handoff: true, text: "Use 8 px grid".into(), number: 2, ..c() };
        let md = markdown("Shop", &[c(), a], &|id| format!("<{id}>"));
        let notes = md.find("## Hand-off notes").unwrap();
        let comments = md.find("## Comments").unwrap();
        assert!(notes < comments && md.contains("- **2** (<n>): Use 8 px grid"));
        assert!(md.contains("### 1. <n> · open"));
    }
}
