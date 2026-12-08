// SPDX-License-Identifier: AGPL-3.0-only
//! Design memory (BUILD §8, step 10; D-157): the project brief, pinned references ("more like
//! this"), decisions with their reasons, named style guides, and taste rules distilled from
//! repeated feedback. Everything here reaches agents through `<beryl_context>` and
//! `get_guidelines`, so they design the way the user already asked.

use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeSet;

/// The project brief (Design Studio, D-145): goals, audience, assumptions, decisions, questions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub text: String,
    #[serde(default)]
    #[specta(type = f64)]
    pub updated: i64,
    #[serde(default)]
    pub by: Option<String>,
}

/// What a new brief starts as.
pub const BRIEF_TEMPLATE: &str = "# Brief\n\n## Goals\n\n\n## Audience\n\n\n## Assumptions\n\n\n## Decisions\n\n\n## Open questions\n\n";

/// The longest brief kept (a brief is a page, not a document).
pub const BRIEF_MAX: usize = 20_000;

/// The one line of the brief every turn carries: the first goal, else the first line of text.
pub fn brief_line(text: &str) -> Option<String> {
    let mut in_goals = false;
    let mut first: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(h) = line.strip_prefix('#') {
            in_goals = h.trim_start_matches('#').trim().eq_ignore_ascii_case("goals");
            continue;
        }
        let item = line.trim_start_matches(['-', '*', '•']).trim();
        if item.is_empty() {
            continue;
        }
        if in_goals {
            return Some(clip(item, 160));
        }
        first.get_or_insert_with(|| clip(item, 160));
    }
    first
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>().trim_end())
    }
}

/// A frame the user pinned as an exemplar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub id: String,
    pub page: String,
    pub frame: String,
    /// The frame's name when pinned.
    pub name: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub by: Option<String>,
    #[serde(default)]
    #[specta(type = f64)]
    pub at: i64,
}

/// A decision and why it was made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub id: String,
    pub what: String,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub by: Option<String>,
    #[serde(default)]
    #[specta(type = f64)]
    pub at: i64,
}

/// A named style guide: brand rules in markdown. Active guides reach every agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StyleGuide {
    pub id: String,
    pub name: String,
    pub text: String,
    #[serde(default = "yes")]
    pub active: bool,
    #[serde(default)]
    #[specta(type = f64)]
    pub updated: i64,
    #[serde(default)]
    pub by: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "lowercase")]
pub enum RuleStatus {
    /// Waiting for the user.
    #[default]
    Proposed,
    /// In every agent's context.
    Approved,
    /// Never proposed again.
    Dismissed,
}

/// A durable rule. The distiller and agents propose; only the user approves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub status: RuleStatus,
    /// `distiller`, `agent:<client>` or `user:<who>`.
    pub source: String,
    /// The feedback it came from (at most three lines).
    #[serde(default)]
    pub evidence: Vec<String>,
    /// How often the feedback came up.
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    #[specta(type = f64)]
    pub at: i64,
}

/// One thing the user said: a chat message, a comment, a decision's reason.
#[derive(Debug, Clone, PartialEq)]
pub struct Feedback {
    pub text: String,
    /// Where it came from (a thread id, a comment id): repeats from one place count once.
    pub from: String,
}

const CUES: &[&str] = &[
    "always", "never", "don't", "dont", "do not", "avoid", "prefer", "use ", "make ", "keep ", "too ", "more ", "less ",
    "should", "stop ", "instead", "no more", "bigger", "smaller", "lighter", "darker", "tighter", "looser",
];

const STOP: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "to", "of", "in", "on", "at", "for", "with", "is", "are", "be", "it", "this",
    "that", "these", "those", "please", "can", "you", "we", "i", "me", "my", "our", "your", "just", "so", "very", "really",
    "again", "also", "all", "some", "here", "there", "it's", "its", "they", "them", "as", "by", "from", "into", "up",
    "down", "out", "if", "then", "than", "too", "more", "less", "should", "would", "could", "will", "do", "does", "make",
    "keep", "use", "let's", "lets", "like", "bit", "little", "much", "lot", "now", "still",
];

/// Sentences that read as a preference or a correction.
fn feedback_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for s in text.split(['.', '!', '?', '\n', ';']) {
        let s = s.trim();
        let n = s.chars().count();
        if !(12..=200).contains(&n) {
            continue;
        }
        let lower = format!("{} ", s.to_lowercase());
        if CUES.iter().any(|c| lower.contains(c)) {
            out.push(s.to_owned());
        }
    }
    out
}

fn stem(w: &str) -> String {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '#' && c != '%');
    for suf in ["ing", "ed", "es", "s"] {
        if w.len() > suf.len() + 3
            && let Some(r) = w.strip_suffix(suf)
        {
            return r.to_owned();
        }
    }
    w.to_owned()
}

/// The words that carry a sentence's meaning: lowercase stems without stop words.
pub fn keywords(s: &str) -> BTreeSet<String> {
    let lower = s.to_lowercase().replace("don't", "not").replace("do not", "not").replace("never", "not");
    lower
        .split(|c: char| c.is_whitespace() || c == ',' || c == ':' || c == '(' || c == ')' || c == '"')
        .map(stem)
        .filter(|w| !w.is_empty() && !STOP.contains(&w.as_str()))
        .collect()
}

pub fn similarity(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    inter / (a.len() + b.len()) as f64 * 2.0
}

/// Two sentences say the same thing at this similarity (Dice on keyword stems).
pub const SAME: f64 = 0.5;

/// Proposes rules from feedback the user repeated (in at least two places), skipping anything
/// close to a rule that already exists, approved or dismissed. Newest wording wins.
pub fn distill(feedback: &[Feedback], existing: &[Rule], now: i64) -> Vec<Rule> {
    struct Cluster {
        keys: BTreeSet<String>,
        lines: Vec<String>,
        from: BTreeSet<String>,
    }
    let mut clusters: Vec<Cluster> = Vec::new();
    for f in feedback {
        for s in feedback_sentences(&f.text) {
            let k = keywords(&s);
            if k.len() < 2 {
                continue;
            }
            match clusters.iter_mut().find(|c| similarity(&c.keys, &k) >= SAME) {
                Some(c) => {
                    c.lines.push(s);
                    c.from.insert(f.from.clone());
                }
                None => clusters.push(Cluster { keys: k, lines: vec![s], from: BTreeSet::from([f.from.clone()]) }),
            }
        }
    }
    let known: Vec<BTreeSet<String>> = existing.iter().map(|r| keywords(&r.text)).collect();
    let mut out = Vec::new();
    for c in clusters {
        if c.from.len() < 2 || known.iter().any(|k| similarity(k, &c.keys) >= SAME) {
            continue;
        }
        let newest = c.lines.last().cloned().unwrap_or_default();
        let mut text = newest.trim().trim_end_matches(['.', '!']).to_owned();
        if let Some(first) = text.get(..1) {
            text = first.to_uppercase() + &text[1..];
        }
        text.push('.');
        let id = format!("r-{:x}", fnv(&text));
        out.push(Rule {
            id,
            text,
            why: Some(format!("You said this {} times.", c.lines.len())),
            status: RuleStatus::Proposed,
            source: "distiller".into(),
            evidence: c.lines.iter().rev().take(3).cloned().collect(),
            count: c.lines.len() as u32,
            at: now,
        });
    }
    out.sort_by(|a, b| b.count.cmp(&a.count).then(a.text.cmp(&b.text)));
    out
}

/// A stable short hash for ids (FNV-1a).
pub fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The user's words in a saved chat thread (the dock's JSON), for the distiller.
pub fn thread_feedback(thread_id: &str, json: &str) -> Vec<Feedback> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    v.get("messages")
        .and_then(|m| m.as_array())
        .map(|msgs| {
            msgs.iter()
                .filter(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
                .filter_map(|m| m.get("text").and_then(|t| t.as_str()))
                .map(|t| Feedback { text: t.to_owned(), from: thread_id.to_owned() })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fb(text: &str, from: &str) -> Feedback {
        Feedback { text: text.into(), from: from.into() }
    }

    #[test]
    fn the_brief_line_is_the_first_goal() {
        assert_eq!(brief_line(BRIEF_TEMPLATE), None);
        let b = "# Brief\n\nA tide app.\n\n## Goals\n\n- Tell surfers in one line if the morning is worth it\n- Second\n";
        assert_eq!(brief_line(b).as_deref(), Some("Tell surfers in one line if the morning is worth it"));
        assert_eq!(brief_line("Just a sentence.").as_deref(), Some("Just a sentence."));
    }

    #[test]
    fn repeated_feedback_becomes_one_proposal() {
        let feedback = vec![
            fb("Make the headings smaller please. And never use pure black text.", "t1"),
            fb("The cards look fine.", "t1"),
            fb("Again: don't use pure black for text, it's too harsh", "t2"),
            fb("never use pure black text", "t2"),
            fb("Headings are too big on mobile", "t3"),
        ];
        let rules = distill(&feedback, &[], 1);
        assert_eq!(rules.len(), 1, "{rules:#?}");
        let r = &rules[0];
        assert_eq!(r.count, 3);
        assert!(r.text.to_lowercase().contains("pure black"), "{}", r.text);
        assert_eq!(r.status, RuleStatus::Proposed);
        assert!(r.evidence.len() <= 3);
        // Said in one thread only: not yet a rule.
        assert!(distill(&feedback[..2], &[], 1).is_empty());
        // Already a rule (even dismissed): not proposed again.
        let mut known = r.clone();
        known.status = RuleStatus::Dismissed;
        assert!(distill(&feedback, &[known], 2).is_empty());
    }

    #[test]
    fn thread_json_yields_the_users_words() {
        let json = r#"{"v":1,"messages":[{"role":"user","text":"Use 8px radius everywhere"},{"role":"assistant","text":"Done"}]}"#;
        let f = thread_feedback("t9", json);
        assert_eq!(f, vec![fb("Use 8px radius everywhere", "t9")]);
        assert!(thread_feedback("x", "not json").is_empty());
    }
}
