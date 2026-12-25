// SPDX-License-Identifier: AGPL-3.0-only
//! Find and replace across a page or a project (D-262): words on the canvas, the words in
//! placeholders and labels, and the names of layers, frames and pages. Formatting inside a text
//! stays: only the matched letters change.

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::model::{Kind, Run, normalize_runs, runs_text};
use crate::ops::{Entries, Op, OpsRequest};
use crate::project::{Project, Result};

/// Words people read that live in attributes.
const WORDS: &[&str] = &["placeholder", "alt", "title", "aria-label", "value", "label"];
/// Hits listed at most; replacing is never cut short.
pub const LIST: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Text,
    Layer,
    Frame,
    Page,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Query {
    pub text: String,
    /// Where to look; everywhere when empty.
    pub places: Vec<Place>,
    pub case: bool,
    /// Whole words only.
    pub word: bool,
    pub regex: bool,
    /// One page, or the whole project.
    pub page: Option<String>,
    /// Only in these layers and what is in them.
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub place: Place,
    pub page: String,
    pub page_name: String,
    /// None for a page's own name.
    pub frame: Option<String>,
    pub frame_name: String,
    /// The layer, frame or page.
    pub id: String,
    /// The attribute the words are in, when they are not the layer's text.
    pub attr: Option<String>,
    pub text: String,
    /// What it becomes, when a replacement was given.
    pub after: Option<String>,
    /// Matches in it.
    pub n: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub hits: Vec<Hit>,
    /// Matches in all, the ones not listed included.
    pub total: u32,
}

/// One place to replace in: a layer (and its attribute), a frame or a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub place: Place,
    pub id: String,
    pub attr: Option<String>,
}

fn matcher(q: &Query) -> std::result::Result<Regex, String> {
    if q.text.is_empty() {
        return Err("nothing to look for".into());
    }
    let mut p = if q.regex { q.text.clone() } else { regex::escape(&q.text) };
    if q.word {
        // `\b` beside a symbol would never match, so only where the text starts or ends in a letter.
        let edge = |c: Option<char>| if c.is_some_and(|c| c.is_alphanumeric() || c == '_') || q.regex { r"\b" } else { "" };
        p = format!("{}(?:{p}){}", edge(q.text.chars().next()), edge(q.text.chars().last()));
    }
    let re = RegexBuilder::new(&p).case_insensitive(!q.case).size_limit(1 << 20).build().map_err(|e| format!("not a valid pattern: {}", e.to_string().lines().last().unwrap_or_default()))?;
    if re.is_match("") {
        return Err("this pattern matches nothing at all, which is everywhere".into());
    }
    Ok(re)
}

fn expand(q: &Query, c: &regex::Captures, with: &str) -> String {
    if !q.regex {
        return with.to_owned();
    }
    let mut out = String::new();
    c.expand(with, &mut out);
    out
}

fn swap(q: &Query, re: &Regex, s: &str, with: &str) -> String {
    re.replace_all(s, |c: &regex::Captures| expand(q, c, with)).into_owned()
}

/// Replaces inside formatted text; new letters take the look of the first letter they replace.
fn swap_runs(q: &Query, re: &Regex, runs: &[Run], with: &str) -> Vec<Run> {
    let full = runs_text(runs);
    let mut spans = Vec::with_capacity(runs.len());
    let mut at = 0;
    for r in runs {
        let n = if r.br { 1 } else { r.text.len() };
        spans.push((at, at + n, r));
        at += n;
    }
    let mut out: Vec<Run> = vec![];
    let keep = |from: usize, to: usize, out: &mut Vec<Run>| {
        for (a, z, r) in spans.iter().filter(|(a, z, _)| *a < to && *z > from) {
            if r.br {
                out.push((*r).clone());
            } else {
                out.push(Run { text: r.text[from.max(*a) - a..to.min(*z) - a].to_owned(), ..(*r).clone() });
            }
        }
    };
    let mut last = 0;
    for c in re.captures_iter(&full) {
        let m = c.get(0).expect("the whole match");
        keep(last, m.start(), &mut out);
        let marks = spans.iter().find(|(a, z, r)| !r.br && *a <= m.start() && m.start() < *z).map(|(_, _, r)| r.marks.clone()).unwrap_or_default();
        for (i, line) in expand(q, &c, with).split('\n').enumerate() {
            if i > 0 {
                out.push(Run { br: true, ..Run::default() });
            }
            out.push(Run { text: line.to_owned(), marks: marks.clone(), br: false });
        }
        last = m.end();
    }
    keep(last, full.len(), &mut out);
    normalize_runs(out)
}

impl Project {
    /// Where the words are, and with `with`, what each place would become.
    pub fn find_text(&mut self, q: &Query, with: Option<&str>) -> Result<std::result::Result<Found, String>> {
        self.scan(q, with, false, None, "").map(|r| r.map(|(f, _)| f))
    }

    /// Replaces everywhere the query finds, or only in `picks`. Returns what changed and what
    /// was left alone (locked layers).
    pub fn replace_text(&mut self, q: &Query, with: &str, picks: Option<&[Pick]>, origin: &str) -> Result<std::result::Result<(Found, Vec<String>), String>> {
        self.scan(q, Some(with), true, picks, origin)
    }

    fn scan(&mut self, q: &Query, with: Option<&str>, write: bool, picks: Option<&[Pick]>, origin: &str) -> Result<std::result::Result<(Found, Vec<String>), String>> {
        let re = match matcher(q) {
            Ok(re) => re,
            Err(e) => return Ok(Err(e)),
        };
        let within = |p: Place| q.places.is_empty() || q.places.contains(&p);
        let picked = |p: Place, id: &str, attr: Option<&str>| picks.is_none_or(|l| l.iter().any(|k| k.place == p && k.id == id && k.attr.as_deref() == attr));
        let count = |s: &str| re.find_iter(s).count() as u32;
        let mut found = Found::default();
        let mut left = vec![];
        let hidden: Vec<String> = self.drafts().into_iter().map(|d| d.page).collect();
        for page in self.pages().into_iter().filter(|p| q.page.as_ref().map_or(!hidden.contains(&p.id), |w| *w == p.id)) {
            let hit = |place, frame: Option<(&str, &str)>, id: &str, attr: Option<&str>, text: String, after: Option<String>, n| Hit {
                place,
                page: page.id.clone(),
                page_name: page.name.clone(),
                frame: frame.map(|f| f.0.to_owned()),
                frame_name: frame.map(|f| f.1.to_owned()).unwrap_or_default(),
                id: id.to_owned(),
                attr: attr.map(str::to_owned),
                text,
                after,
                n,
            };
            let mut add = |h: Hit| {
                found.total += h.n;
                if found.hits.len() < LIST {
                    found.hits.push(h);
                }
            };
            let n = count(&page.name);
            if q.ids.is_empty() && within(Place::Page) && n > 0 && picked(Place::Page, &page.id, None) {
                let after = with.map(|w| swap(q, &re, &page.name, w));
                if write && let Some(a) = after.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
                    self.rename_page(&page.id, a)?;
                }
                add(hit(Place::Page, None, &page.id, None, page.name.clone(), after, n));
            }
            let pg = self.page(&page.id)?;
            let mut work: Vec<(String, Vec<Op>, Option<String>)> = vec![];
            for f in pg.frames() {
                let Some(node) = pg.node(&f) else { continue };
                let name = node.name.clone().unwrap_or_else(|| "Frame".into());
                let whole = q.ids.is_empty() || q.ids.contains(&f);
                let at = Some((f.as_str(), name.as_str()));
                let (mut ops, mut renamed) = (vec![], None);
                let n = count(&name);
                if whole && within(Place::Frame) && n > 0 && picked(Place::Frame, &f, None) {
                    let after = with.map(|w| swap(q, &re, &name, w));
                    renamed = after.clone().map(|a| a.trim().to_owned()).filter(|a| !a.is_empty());
                    add(hit(Place::Frame, at, &f, None, name.clone(), after, n));
                }
                let ids: Vec<String> = if whole { pg.subtree(&f) } else { pg.subtree(&f).into_iter().filter(|i| q.ids.contains(i)).flat_map(|i| pg.subtree(&i)).collect() };
                let mut seen = std::collections::HashSet::new();
                for id in ids.into_iter().filter(|i| *i != f && seen.insert(i.clone())) {
                    let Some(d) = pg.node(&id) else { continue };
                    let mut mine = vec![];
                    let text = runs_text(&d.text);
                    let n = count(&text);
                    if within(Place::Text) && d.kind == Kind::Text && n > 0 && picked(Place::Text, &id, None) {
                        let runs = with.map(|w| swap_runs(q, &re, &d.text, w));
                        add(hit(Place::Text, at, &id, None, text, runs.as_deref().map(runs_text), n));
                        mine.extend(runs.map(|r| Op::SetText { id: id.clone(), text: None, runs: Some(r) }));
                    }
                    for (k, v) in d.attrs.iter().filter(|(k, _)| within(Place::Text) && WORDS.contains(&k.as_str())) {
                        let n = count(v);
                        if n > 0 && picked(Place::Text, &id, Some(k)) {
                            let after = with.map(|w| swap(q, &re, v, w));
                            add(hit(Place::Text, at, &id, Some(k), v.clone(), after.clone(), n));
                            mine.extend(after.map(|a| Op::SetAttributes { id: id.clone(), attributes: Entries(vec![(k.clone(), Some(a))]) }));
                        }
                    }
                    if let Some(name) = d.name.as_deref().filter(|_| within(Place::Layer)) {
                        let n = count(name);
                        if n > 0 && picked(Place::Layer, &id, None) {
                            let after = with.map(|w| swap(q, &re, name, w));
                            add(hit(Place::Layer, at, &id, None, name.to_owned(), after.clone(), n));
                            mine.extend(after.map(|a| Op::Rename { id: id.clone(), name: Some(a.trim().to_owned()).filter(|a| !a.is_empty()) }));
                        }
                    }
                    if d.locked && !mine.is_empty() {
                        left.push(id);
                    } else {
                        ops.extend(mine);
                    }
                }
                if write && (!ops.is_empty() || renamed.is_some()) {
                    work.push((f, ops, renamed));
                }
            }
            if work.is_empty() {
                continue;
            }
            self.as_one(&page.id, origin, |p| {
                for (frame, ops, renamed) in work {
                    if !ops.is_empty() {
                        p.apply_ops(&page.id, &OpsRequest { frame: frame.clone(), rev: None, ops, mutation_id: None }, origin)?;
                    }
                    if let Some(name) = renamed
                        && let Some(b) = p.page(&page.id)?.node(&frame).and_then(|n| n.frame)
                    {
                        p.update_frame(&page.id, origin, &frame, b, Some(Some(&name)))?;
                    }
                }
                Ok(())
            })?;
        }
        Ok(Ok((found, left)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FrameBox;
    use crate::ops::Position;

    fn desk() -> (Project, String, String, tempfile::TempDir) {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "Words").unwrap();
        let page = p.pages()[0].id.clone();
        p.rename_page(&page, "Trip list").unwrap();
        let f = p.create_frame(&page, "user:local", Some("Trip detail"), FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
        let html = r#"<div data-b-name="Trip card"><h1>Your <strong>Trip</strong> to Rome</h1><p>Trips and trip notes</p><input placeholder="Search a trip"></div>"#;
        p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::InsertHtml { parent: f.clone(), html: html.into(), position: Position::Last }], mutation_id: None }, "user:local").unwrap();
        (p, page, f, tmp)
    }

    fn html(p: &mut Project, page: &str, f: &str) -> String {
        p.page(page).unwrap().html(f, crate::html::SerializeOpts { meta: true })
    }

    #[test]
    fn finds_words_and_names_and_says_what_they_become() {
        let (mut p, ..) = desk();
        let r = p.find_text(&Query { text: "trip".into(), ..Default::default() }, Some("journey")).unwrap().unwrap();
        assert_eq!(r.total, 7, "{:#?}", r.hits);
        assert!(r.hits.iter().any(|h| h.place == Place::Page) && r.hits.iter().any(|h| h.place == Place::Frame) && r.hits.iter().any(|h| h.place == Place::Layer));
        assert!(r.hits.iter().any(|h| h.attr.as_deref() == Some("placeholder") && h.after.as_deref() == Some("Search a journey")));
        let word = p.find_text(&Query { text: "trip".into(), word: true, places: vec![Place::Text], ..Default::default() }, None).unwrap().unwrap();
        assert_eq!(word.total, 3, "not inside Trips");
        assert!(p.find_text(&Query { text: "(".into(), regex: true, ..Default::default() }, None).unwrap().is_err());
    }

    #[test]
    fn replaces_and_keeps_formatting_and_the_rest() {
        let (mut p, page, f, _t) = desk();
        let q = Query { text: "Trip".into(), case: true, places: vec![Place::Text, Place::Frame], ..Default::default() };
        p.replace_text(&q, "Tour", None, "user:local").unwrap().unwrap();
        let h = html(&mut p, &page, &f);
        assert!(h.contains("Your <strong>Tour</strong> to Rome") && h.contains("Tours and trip notes") && h.contains("Search a trip"), "{h}");
        assert!(h.contains("Tour detail") && h.contains("Trip card"), "the layer's name was not asked for: {h}");
        assert_eq!(p.pages()[0].name, "Trip list");
    }

    #[test]
    fn a_match_across_formatting_takes_the_first_look_and_patterns_reorder() {
        let (mut p, page, f, _t) = desk();
        p.replace_text(&Query { text: "Your Trip".into(), ..Default::default() }, "A day", None, "user:local").unwrap().unwrap();
        assert!(html(&mut p, &page, &f).contains("A day to Rome"));
        p.replace_text(&Query { text: r"(\w+) to (\w+)".into(), regex: true, ..Default::default() }, "$2, $1", None, "user:local").unwrap().unwrap();
        assert!(html(&mut p, &page, &f).contains("A Rome, day"));
    }

    #[test]
    fn only_the_picked_place_changes() {
        let (mut p, page, f, _t) = desk();
        let q = Query { text: "trip".into(), ..Default::default() };
        let r = p.find_text(&q, None).unwrap().unwrap();
        let one = r.hits.iter().find(|h| h.attr.is_some()).unwrap();
        let pick = Pick { place: one.place, id: one.id.clone(), attr: one.attr.clone() };
        p.replace_text(&q, "tour", Some(&[pick]), "user:local").unwrap().unwrap();
        let h = html(&mut p, &page, &f);
        assert!(h.contains("Search a tour") && h.contains("Trips and trip notes"), "{h}");
    }
}
