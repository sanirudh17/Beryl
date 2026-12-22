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
/// What a mark on a comment can be (D-220).
pub const MARK_TOOLS: &[&str] = &["box", "ellipse", "arrow", "pen", "text"];
/// The most marks one comment carries.
pub const MAX_MARKS: usize = 40;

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

/// A mark drawn on a comment (D-220): the user circles, points at and writes on the design, and
/// the agent reads each mark with its place in the frame and the layers under it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub id: String,
    /// box, ellipse, arrow, pen or text.
    pub tool: String,
    /// Frame coordinates. A box, an ellipse and an arrow run from the first point to the last; a
    /// pen stroke passes through them all; text sits at the first.
    pub points: Vec<(f64, f64)>,
    /// `#rrggbb`.
    pub color: String,
    /// Stroke width in frame pixels (for text, its size).
    pub width: f64,
    #[serde(default)]
    pub text: Option<String>,
    /// The layers under the mark when it was drawn, deepest first.
    #[serde(default)]
    pub layers: Vec<String>,
}

impl Mark {
    /// Its bounds in frame coordinates: x, y, w, h (for text, an estimate from its size and words).
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        if self.tool == "text" {
            let (x, y) = self.points.first().copied().unwrap_or_default();
            let text = self.text.as_deref().unwrap_or("");
            let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f64;
            let lines = text.lines().count().max(1) as f64;
            return (x, y, longest * self.width * 0.56, lines * self.width * 1.25);
        }
        let xs = self.points.iter().map(|p| p.0);
        let ys = self.points.iter().map(|p| p.1);
        let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        if x0 > x1 {
            return (0.0, 0.0, 0.0, 0.0);
        }
        (x0, y0, x1 - x0, y1 - y0)
    }
}

/// A plain colour name for a mark's hex colour, so "the red circle" means something to an agent.
pub fn color_name(hex: &str) -> &'static str {
    let h = hex.trim_start_matches('#');
    let Ok(v) = u32::from_str_radix(h, 16) else { return "coloured" };
    if h.len() != 6 {
        return "coloured";
    }
    let (r, g, b) = (((v >> 16) & 255) as f64 / 255.0, ((v >> 8) & 255) as f64 / 255.0, (v & 255) as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 0.12 {
        return if l < 0.25 { "black" } else if l > 0.8 { "white" } else { "grey" };
    }
    let mut hue = if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } * 60.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    match hue as u32 {
        0..=14 | 345..=360 => "red",
        15..=40 => "orange",
        41..=65 => "yellow",
        66..=165 => "green",
        166..=200 => "teal",
        201..=255 => "blue",
        256..=290 => "violet",
        _ => "pink",
    }
}

/// One line per mark, for the agent's brief: what it is, where, and what it sits on.
pub fn describe_marks(marks: &[Mark], name_of: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    marks
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let (x, y, w, h) = m.bounds();
            let r = |v: f64| v.round() as i64;
            let what = match m.tool.as_str() {
                "arrow" => {
                    let (a, b) = (m.points.first().copied().unwrap_or_default(), m.points.last().copied().unwrap_or_default());
                    format!("arrow from {}, {} to {}, {} (it points at the end)", r(a.0), r(a.1), r(b.0), r(b.1))
                }
                "text" => format!("text “{}” at {}, {}", m.text.as_deref().unwrap_or("").replace('\n', " "), r(x), r(y)),
                "pen" => format!("freehand stroke over {}, {}, {} × {}", r(x), r(y), r(w), r(h)),
                t => format!("{t} around {}, {}, {} × {}", r(x), r(y), r(w), r(h)),
            };
            let on: Vec<String> = m
                .layers
                .iter()
                .take(3)
                .map(|id| match name_of(id) {
                    Some(n) => format!("{n} ({id})"),
                    None => id.clone(),
                })
                .collect();
            let on = if on.is_empty() { String::new() } else { format!(", on {}", on.join(" › ")) };
            format!("{}. {} {}{on}", i + 1, color_name(&m.color), what)
        })
        .collect()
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
    /// Left for an agent outside Beryl to pick up (D-245): `any`, or the client's name
    /// (`claude-code`). It waits as `queued` until one claims it.
    #[serde(default)]
    pub to: Option<String>,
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
    /// Marks drawn with the comment (D-220): boxes, ellipses, arrows, strokes and words on the
    /// design, each in frame coordinates. The crop is taken with them drawn in.
    #[serde(default)]
    pub marks: Vec<Mark>,
}

/// A claimed comment nobody has touched for this long can be claimed again (its agent stopped).
pub const CLAIM_STALE_MS: f64 = 15.0 * 60.0 * 1000.0;

/// Whether `client` may be handed this comment: it is addressed to it, or to any agent.
pub fn addressed_to(c: &Comment, client: &str) -> bool {
    c.to.as_deref().is_some_and(|t| t == "any" || t == client)
}

/// Whether `client` can take this comment now, or why not. One it already holds is still its own.
pub fn can_claim(c: &Comment, client: &str, now: f64) -> Result<(), String> {
    if c.to.is_some() && !addressed_to(c, client) {
        return Err(format!("comment {} is for {}", c.number, c.to.as_deref().unwrap_or_default()));
    }
    let holder = c.agent.as_deref();
    match c.status.as_str() {
        "resolved" => Err(format!("comment {} is resolved", c.number)),
        "review" => Err(format!("comment {} is waiting for the user's review", c.number)),
        "working" if holder == Some(client) => Ok(()),
        "working" if c.to.is_some() && now - c.updated > CLAIM_STALE_MS => Ok(()),
        "working" => Err(format!("comment {} is being worked on by {}", c.number, holder.unwrap_or("another agent"))),
        // Sent to a chat in Beryl's dock: that chat has it.
        "queued" if c.to.is_none() => Err(format!("comment {} was sent to {} in Beryl", c.number, holder.unwrap_or("an agent"))),
        _ => Ok(()),
    }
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
    if c.to.as_deref().is_some_and(|t| !ok_id(t)) {
        return Err("a comment is for `any` agent or one by its client name".into());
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
    if c.marks.len() > MAX_MARKS {
        return Err(format!("a comment carries up to {MAX_MARKS} marks"));
    }
    for m in &c.marks {
        if !MARK_TOOLS.contains(&m.tool.as_str()) {
            return Err(format!("a mark is one of {}", MARK_TOOLS.join(", ")));
        }
        let need = if m.tool == "text" { 1 } else { 2 };
        if m.points.len() < need || m.points.len() > 4000 {
            return Err(format!("a {} mark has {need} to 4,000 points", m.tool));
        }
        if m.points.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
            return Err("a mark's points are numbers".into());
        }
        let hex = m.color.strip_prefix('#').unwrap_or("");
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("a mark's colour is #rrggbb, not {:?}", m.color));
        }
        if !(m.width.is_finite() && (0.5..=96.0).contains(&m.width)) {
            return Err("a mark's width is 0.5 to 96".into());
        }
        if m.tool == "text" && m.text.as_deref().is_none_or(|t| t.trim().is_empty()) {
            return Err("a text mark has words".into());
        }
        if m.text.as_deref().is_some_and(|t| t.len() > 500) || m.layers.len() > 16 || m.id.len() > 64 {
            return Err("a mark holds up to 500 characters and 16 layers".into());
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
        if !c.marks.is_empty() {
            for line in describe_marks(&c.marks, &|id| Some(names(id))) {
                out.push_str(&format!("- Mark {line}\n"));
            }
            out.push('\n');
        }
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

    fn mark(tool: &str, points: Vec<(f64, f64)>) -> Mark {
        Mark { id: "m1".into(), tool: tool.into(), points, color: "#e5484d".into(), width: 3.0, ..Default::default() }
    }

    #[test]
    fn marks_are_checked() {
        let ok = Comment { marks: vec![mark("box", vec![(0.0, 0.0), (40.0, 20.0)])], ..c() };
        assert!(check(&ok).is_ok());
        let bad = |m: Mark| check(&Comment { marks: vec![m], ..c() }).is_err();
        assert!(bad(mark("laser", vec![(0.0, 0.0), (1.0, 1.0)])));
        assert!(bad(mark("arrow", vec![(0.0, 0.0)])), "an arrow needs two ends");
        assert!(bad(Mark { color: "red".into(), ..mark("box", vec![(0.0, 0.0), (1.0, 1.0)]) }));
        assert!(bad(Mark { width: 0.0, ..mark("box", vec![(0.0, 0.0), (1.0, 1.0)]) }));
        assert!(bad(mark("box", vec![(f64::NAN, 0.0), (1.0, 1.0)])));
        assert!(bad(mark("text", vec![(4.0, 4.0)])), "a text mark has words");
        assert!(!bad(Mark { text: Some("Hear it".into()), ..mark("text", vec![(4.0, 4.0)]) }));
        let many = Comment { marks: vec![mark("pen", vec![(0.0, 0.0), (1.0, 1.0)]); MAX_MARKS + 1], ..c() };
        assert!(check(&many).is_err());
    }

    #[test]
    fn marks_describe_where_they_are_and_what_they_sit_on() {
        let m = vec![
            Mark { layers: vec!["btn".into(), "row".into()], ..mark("ellipse", vec![(10.4, 20.0), (110.0, 60.0)]) },
            Mark { color: "#2f6feb".into(), ..mark("arrow", vec![(0.0, 100.0), (50.0, 70.0)]) },
            Mark { color: "#111111".into(), text: Some("Hear it".into()), ..mark("text", vec![(12.0, 8.0)]) },
        ];
        let lines = describe_marks(&m, &|id| (id == "btn").then(|| "Buy button".to_string()));
        assert_eq!(lines[0], "1. red ellipse around 10, 20, 100 × 40, on Buy button (btn) › row");
        assert_eq!(lines[1], "2. blue arrow from 0, 100 to 50, 70 (it points at the end)");
        assert_eq!(lines[2], "3. black text “Hear it” at 12, 8");
        // A text mark has a size: what it covers, not a point.
        let (_, _, w, h) = m[2].bounds();
        assert!(w > 10.0 && h > 3.0, "{w} × {h}");
        let md = markdown("Shop", &[Comment { marks: m, ..c() }], &|id| format!("<{id}>"));
        assert!(md.contains("- Mark 1. red ellipse"), "{md}");
    }

    #[test]
    fn older_comments_without_marks_still_load() {
        let v = serde_json::to_value(c()).unwrap();
        let mut o = v.as_object().unwrap().clone();
        o.remove("marks");
        let back: Comment = serde_json::from_value(serde_json::Value::Object(o)).unwrap();
        assert!(back.marks.is_empty());
    }

    #[test]
    fn colours_have_plain_names() {
        for (hex, name) in [("#e5484d", "red"), ("#f5a524", "orange"), ("#f5d90a", "yellow"), ("#30a46c", "green"), ("#2f6feb", "blue"), ("#8e4ec6", "violet"), ("#e93d82", "pink"), ("#111111", "black"), ("#ffffff", "white"), ("nope", "coloured")] {
            assert_eq!(color_name(hex), name, "{hex}");
        }
    }
}
