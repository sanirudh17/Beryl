// SPDX-License-Identifier: AGPL-3.0-only
//! A frame edited as a file (D-261): what someone changed in the file since Beryl wrote it, as
//! ops on the canvas as it is now. Three texts meet here: the file as it was written (`base`),
//! the file as it is (`file`) and the canvas (`now`). Only what the file changed becomes ops, so
//! the user's own work, links, materials and breakpoints stay. Where the canvas changed the same
//! thing, the op waits as a conflict for someone to choose.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::html::{self, NodeTree, SerializeOpts, Source};
use crate::model::{Kind, NodeData, TEXT_RUN_TAG, runs_text};
use crate::ops::{Entries, Op, Position};

/// Something both sides changed. `op` is the file's version of it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Conflict {
    pub id: String,
    /// `text`, a CSS property, an attribute, `removed`…
    pub what: String,
    pub file: String,
    pub canvas: String,
    pub op: Op,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Merge {
    pub ops: Vec<Op>,
    pub conflicts: Vec<Conflict>,
}

/// A frame's markup, flat: every node by id, with its children in order.
#[derive(Default)]
struct Flat {
    root: String,
    nodes: HashMap<String, NodeData>,
    kids: HashMap<String, Vec<String>>,
    parent: HashMap<String, String>,
    /// Ids in reading order.
    order: Vec<String>,
}

impl Source for Flat {
    fn node(&self, id: &str) -> Option<NodeData> {
        self.nodes.get(id).cloned()
    }
    fn children(&self, id: &str) -> Vec<String> {
        self.kids.get(id).cloned().unwrap_or_default()
    }
}

/// Text beside elements carries no id in a file; it is known by its place.
fn loose(parent: &str, n: usize) -> String {
    format!("~{parent}:{n}")
}

fn is_loose(d: &NodeData) -> bool {
    d.kind == Kind::Text && d.tag == TEXT_RUN_TAG
}

impl Flat {
    fn add(&mut self, t: NodeTree, parent: Option<&str>) {
        let id = t.data.id.clone();
        if let Some(p) = parent {
            self.parent.insert(id.clone(), p.to_owned());
            self.kids.entry(p.to_owned()).or_default().push(id.clone());
        }
        self.order.push(id.clone());
        self.nodes.insert(id.clone(), t.data);
        let mut n = 0;
        for mut c in t.children {
            if is_loose(&c.data) {
                c.data.id = loose(&id, n);
                n += 1;
            }
            self.add(c, Some(&id));
        }
    }

    fn kids(&self, id: &str) -> &[String] {
        self.kids.get(id).map_or(&[], Vec::as_slice)
    }

    fn html(&self, id: &str) -> String {
        html::to_html(self, id, SerializeOpts { meta: true })
    }

    fn rename(&mut self, from: &str, to: String) {
        if let Some(mut d) = self.nodes.remove(from) {
            d.id = to.clone();
            self.nodes.insert(to.clone(), d);
        }
        if let Some(p) = self.parent.remove(from) {
            for k in self.kids.get_mut(&p).into_iter().flatten().filter(|k| *k == from) {
                *k = to.clone();
            }
            self.parent.insert(to.clone(), p);
        }
        for k in self.order.iter_mut().filter(|k| *k == from) {
            *k = to.clone();
        }
    }
}

/// Reads a frame's markup. Elements without an id, or with one used twice (a copied block), get
/// a new one.
fn flat(text: &str) -> Result<Flat, String> {
    let parsed = crate::sanitize::parse(text);
    let mut used = HashSet::new();
    let mut ids = |given: Option<&str>| match given {
        Some(g) if used.insert(g.to_owned()) => g.to_owned(),
        _ => crate::id::new_id(),
    };
    let (mut trees, _) = html::build(&parsed.roots, &mut ids);
    if trees.len() != 1 {
        return Err("the file must keep one element around everything: the frame".into());
    }
    let root = trees.remove(0);
    let mut f = Flat { root: root.data.id.clone(), ..Default::default() };
    f.add(root, None);
    Ok(f)
}

/// Which loose texts of `file` are the ones in `base`: the same words first, then by place. The
/// rest are new.
fn match_loose(base: &Flat, file: &mut Flat) {
    let parents: Vec<String> = file.kids.keys().cloned().collect();
    for p in parents {
        let texts = |f: &Flat| -> Vec<(String, String)> { f.kids(&p).iter().filter_map(|k| f.nodes.get(k).filter(|d| is_loose(d)).map(|d| (k.clone(), runs_text(&d.text)))).collect() };
        let (b, f) = (texts(base), texts(file));
        if f.is_empty() || b.iter().map(|x| &x.1).eq(f.iter().map(|x| &x.1)) {
            continue;
        }
        let mut free: Vec<Option<&(String, String)>> = b.iter().map(Some).collect();
        let mut to: Vec<Option<String>> = vec![None; f.len()];
        for (i, (_, t)) in f.iter().enumerate() {
            if let Some(s) = free.iter_mut().find(|s| s.is_some_and(|x| x.1 == *t)) {
                to[i] = s.take().map(|x| x.0.clone());
            }
        }
        for t in to.iter_mut().filter(|t| t.is_none()) {
            *t = free.iter_mut().find(|s| s.is_some()).and_then(Option::take).map(|x| x.0.clone());
        }
        // Through names nobody has, since old and new places overlap.
        for (i, (k, _)) in f.iter().enumerate() {
            file.rename(k, format!("^{p}:{i}"));
        }
        for (i, t) in to.into_iter().enumerate() {
            file.rename(&format!("^{p}:{i}"), t.unwrap_or_else(|| format!("+{p}:{i}")));
        }
    }
}

type Pairs = [(String, String)];

/// What `file` changed in a list of names and values: `(name, before, after)`.
fn changed<'a>(base: &'a Pairs, file: &'a Pairs) -> Vec<(&'a str, Option<&'a str>, Option<&'a str>)> {
    fn get<'b>(l: &'b Pairs, k: &str) -> Option<&'b str> {
        l.iter().rev().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
    }
    let names: BTreeSet<&str> = base.iter().chain(file).map(|(k, _)| k.as_str()).collect();
    names.into_iter().map(|k| (k, get(base, k), get(file, k))).filter(|(_, b, f)| b != f).collect()
}

fn value(l: &Pairs, k: &str) -> Option<String> {
    l.iter().rev().find(|(x, _)| x == k).map(|(_, v)| v.clone())
}

struct Merger<'a> {
    base: Flat,
    file: Flat,
    now: Flat,
    /// The canvas id of a text that has none in the file.
    text_id: &'a dyn Fn(&str, usize) -> Option<String>,
    out: Merge,
}

impl Merger<'_> {
    /// The id on the canvas, when the node is still there.
    fn real(&self, id: &str) -> Option<String> {
        if let Some(rest) = id.strip_prefix('~') {
            let (p, n) = rest.rsplit_once(':')?;
            return (self.text_id)(p, n.parse().ok()?);
        }
        self.now.nodes.contains_key(id).then(|| id.to_owned())
    }

    /// Adds an op, or a conflict when the canvas has changed the same thing to something else.
    fn put(&mut self, id: &str, what: &str, base: Option<String>, file: Option<String>, now: Option<String>, op: Op) {
        if now == file {
            return;
        }
        if now == base {
            self.out.ops.push(op);
        } else {
            self.out.conflicts.push(Conflict { id: id.into(), what: what.into(), file: file.unwrap_or_default(), canvas: now.unwrap_or_default(), op });
        }
    }

    fn entries(&mut self, id: &str, what: &str, pick: fn(&NodeData) -> &Pairs, op: fn(String, Entries) -> Op) {
        let (b, f, n) = (self.base.nodes[id].clone(), self.file.nodes[id].clone(), self.now.nodes[id].clone());
        let mut clean = vec![];
        for (k, was, is) in changed(pick(&b), pick(&f)) {
            let now = value(pick(&n), k);
            if now.as_deref() == is {
                continue;
            }
            if now.as_deref() == was {
                clean.push((k.to_owned(), is.map(str::to_owned)));
            } else {
                let one = Entries(vec![(k.to_owned(), is.map(str::to_owned))]);
                let label = if what.is_empty() { k.to_owned() } else { format!("{what} {k}") };
                self.out.conflicts.push(Conflict { id: id.into(), what: label, file: is.unwrap_or_default().into(), canvas: now.unwrap_or_default(), op: op(id.to_owned(), one) });
            }
        }
        if !clean.is_empty() {
            self.out.ops.push(op(id.to_owned(), Entries(clean)));
        }
    }

    /// One node that is in the file as it was and as it is.
    fn node(&mut self, id: &str) {
        let (b, f) = (self.base.nodes[id].clone(), self.file.nodes[id].clone());
        let Some(real) = self.real(id) else {
            if b != f {
                self.out.conflicts.push(Conflict { id: id.into(), what: "removed on the canvas".into(), file: "changed".into(), canvas: "removed".into(), op: Op::Delete { ids: vec![] } });
            }
            return;
        };
        if is_loose(&f) {
            if b.text != f.text {
                let n = self.now.nodes.get(id).map(|n| runs_text(&n.text));
                self.put(&real, "text", Some(runs_text(&b.text)), Some(runs_text(&f.text)), n, Op::SetText { id: real.clone(), text: None, runs: Some(f.text) });
            }
            return;
        }
        let n = self.now.nodes[id].clone();
        self.entries(id, "", |d| &d.style, |id, styles| Op::SetStyles { id, styles });
        self.entries(id, "attribute", |d| &d.attrs, |id, attributes| Op::SetAttributes { id, attributes });
        self.entries(id, "material", |d| &d.mat, |id, material| Op::SetMaterial { ids: vec![id], material });
        if b.name != f.name && f.kind != Kind::Frame && id != self.file.root {
            self.put(id, "name", b.name.clone(), f.name.clone(), n.name.clone(), Op::Rename { id: id.into(), name: f.name.clone() });
        }
        if b.role != f.role {
            self.put(id, "role", b.role.clone(), f.role.clone(), n.role.clone(), Op::SetRole { id: id.into(), role: f.role.clone() });
        }
        if b.text != f.text && f.kind == Kind::Text && n.kind == Kind::Text {
            let same = n.text == b.text;
            let op = Op::SetText { id: id.into(), text: None, runs: Some(f.text.clone()) };
            if n.text != f.text {
                if same { self.out.ops.push(op) } else { self.out.conflicts.push(Conflict { id: id.into(), what: "text".into(), file: runs_text(&f.text), canvas: runs_text(&n.text), op }) }
            }
        }
        if b.svg != f.svg {
            let html = self.file.html(id);
            self.put(id, "drawing", b.svg, f.svg, n.svg, Op::ReplaceHtml { id: id.into(), html });
        }
    }

    /// Nodes whose tag or kind changed are written whole: `<div>` to `<section>`, or a paragraph
    /// that got children.
    fn swapped(&self, id: &str) -> bool {
        let (b, f) = (&self.base.nodes[id], &self.file.nodes[id]);
        id != self.file.root && !is_loose(f) && (b.tag != f.tag || b.kind != f.kind)
    }

    /// New nodes, and old ones in new places. Goes down from the frame, so a parent is there
    /// before its children.
    fn places(&mut self, swapped: &HashSet<String>) {
        for p in self.file.order.clone() {
            if swapped.contains(&p) {
                continue;
            }
            let kids = self.file.kids(&p).to_vec();
            let is_new = !self.base.nodes.contains_key(&p);
            if kids.is_empty() || (!is_new && self.real(&p).is_none()) {
                continue;
            }
            // Children that kept their order stay where they are; the fewest others move.
            let at: HashMap<&String, usize> = self.base.kids(&p).iter().enumerate().map(|(i, k)| (k, i)).collect();
            let old: Vec<(usize, String)> = kids.iter().filter_map(|k| at.get(k).map(|i| (*i, k.clone()))).collect();
            let stay = longest_rising(&old);
            let mut after: Option<String> = None;
            let mut fresh: Vec<String> = vec![];
            let mut ops: Vec<Op> = vec![];
            let place = |after: &Option<String>| after.clone().map_or(Position::First, Position::After);
            for k in &kids {
                if !self.base.nodes.contains_key(k) {
                    // Inside a new parent it is already written with it.
                    if !is_new {
                        fresh.push(k.clone());
                    } else if !k.starts_with(['+', '~']) {
                        after = Some(k.clone());
                    }
                    continue;
                }
                if !fresh.is_empty() {
                    ops.push(self.insert(&p, &fresh, place(&after)));
                    after = fresh.iter().rev().find(|f| !f.starts_with(['+', '~'])).cloned().or(after);
                    fresh.clear();
                }
                let Some(real) = self.real(k) else { continue };
                if !stay.contains(k) {
                    ops.push(Op::Reparent { id: real.clone(), parent: p.clone(), position: place(&after) });
                }
                after = Some(real);
            }
            if !fresh.is_empty() {
                ops.push(self.insert(&p, &fresh, place(&after)));
            }
            self.out.ops.extend(ops);
        }
    }

    /// New siblings in one go, without the old nodes moved into them (those come after).
    fn insert(&self, parent: &str, ids: &[String], position: Position) -> Op {
        struct New<'a>(&'a Flat, &'a Flat);
        impl Source for New<'_> {
            fn node(&self, id: &str) -> Option<NodeData> {
                self.0.node(id)
            }
            fn children(&self, id: &str) -> Vec<String> {
                self.0.kids(id).iter().filter(|k| !self.1.nodes.contains_key(*k)).cloned().collect()
            }
        }
        let src = New(&self.file, &self.base);
        Op::InsertHtml { parent: parent.to_owned(), html: ids.iter().map(|i| html::to_html(&src, i, SerializeOpts { meta: true })).collect(), position }
    }

    fn removals(&mut self, swapped: &HashSet<String>) {
        let mut gone = vec![];
        for id in self.base.order.clone() {
            if self.file.nodes.contains_key(&id) {
                continue;
            }
            // Under a removed or rewritten parent it goes with that one.
            if self.base.parent.get(&id).is_some_and(|p| !self.file.nodes.contains_key(p) || swapped.contains(p)) {
                continue;
            }
            let Some(real) = self.real(&id) else { continue };
            let op = Op::Delete { ids: vec![real.clone()] };
            if self.touched(&id) {
                self.out.conflicts.push(Conflict { id: real, what: "removed in the file".into(), file: "removed".into(), canvas: "changed".into(), op });
            } else {
                gone.push(op);
            }
        }
        self.out.ops.extend(gone);
    }

    /// Whether the canvas changed a node or anything in it since the file was written.
    fn touched(&self, id: &str) -> bool {
        self.base.nodes.get(id) != self.now.nodes.get(id) || self.base.kids(id) != self.now.kids(id) || self.base.kids(id).iter().any(|k| self.touched(k))
    }
}

/// The ids of the longest run that already rises, so everything else is what moved.
fn longest_rising(l: &[(usize, String)]) -> HashSet<String> {
    let mut best: Vec<(usize, Option<usize>)> = vec![];
    for i in 0..l.len() {
        let from = (0..i).filter(|j| l[*j].0 < l[i].0).max_by_key(|j| best[*j].0);
        best.push((from.map_or(1, |j| best[j].0 + 1), from));
    }
    let mut at = (0..l.len()).rev().max_by_key(|i| best[*i].0);
    let mut out = HashSet::new();
    while let Some(i) = at {
        out.insert(l[i].1.clone());
        at = best[i].1;
    }
    out
}

/// Whether two texts hold the same frame: line breaks and spaces between tags do not count, a
/// layer without an id does.
pub fn same(a: &str, b: &str) -> bool {
    match (flat(a), flat(b)) {
        (Ok(a), Ok(b)) => a.html(&a.root) == b.html(&b.root),
        _ => false,
    }
}

/// What the file changed, for the canvas as it is now. The texts are a frame's markup
/// (`Page::html` with meta); `text_id(parent, n)` names the canvas's nth loose text in a parent.
pub fn merge(base: &str, file: &str, now: &str, text_id: &dyn Fn(&str, usize) -> Option<String>) -> Result<Merge, String> {
    let (base, mut file, now) = (flat(base)?, flat(file)?, flat(now)?);
    if file.root != base.root {
        return Err("the frame's own data-b-id was changed or removed; put it back".into());
    }
    match_loose(&base, &mut file);
    let mut m = Merger { base, file, now, text_id, out: Merge::default() };
    let mut swapped: HashSet<String> = HashSet::new();
    let both: Vec<String> = m.file.order.iter().filter(|i| m.base.nodes.contains_key(*i)).cloned().collect();
    for id in &both {
        let under = m.file.parent.get(id).is_some_and(|p| swapped.contains(p));
        if under {
            swapped.insert(id.clone());
        } else if m.swapped(id) {
            swapped.insert(id.clone());
            let op = Op::ReplaceHtml { id: id.clone(), html: m.file.html(id) };
            if m.real(id).is_none() || m.touched(id) {
                m.out.conflicts.push(Conflict { id: id.clone(), what: "element".into(), file: format!("<{}>", m.file.nodes[id].tag), canvas: "changed".into(), op });
            } else {
                m.out.ops.push(op);
            }
        }
    }
    // What is new inside a rewritten element came with it.
    for id in m.file.order.clone() {
        if m.file.parent.get(&id).is_some_and(|p| swapped.contains(p)) {
            swapped.insert(id);
        }
    }
    m.places(&swapped);
    for id in both.iter().filter(|i| !swapped.contains(*i)) {
        m.node(id);
    }
    m.removals(&swapped);
    Ok(m.out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FrameBox;
    use crate::ops::OpsRequest;
    use crate::project::Project;

    const AGENT: &str = "system:files";
    const USER: &str = "user:local";

    struct Desk {
        p: Project,
        page: String,
        frame: String,
        base: String,
        _tmp: tempfile::TempDir,
    }

    impl Desk {
        fn new(html: &str) -> Desk {
            let tmp = tempfile::tempdir().unwrap();
            let mut p = Project::create(tmp.path(), "Files").unwrap();
            let page = p.pages()[0].id.clone();
            let frame = p.create_frame(&page, USER, Some("Home"), FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
            let mut d = Desk { p, page, frame: frame.clone(), base: String::new(), _tmp: tmp };
            d.ops(vec![Op::InsertHtml { parent: frame, html: html.into(), position: Position::Last }], USER);
            d.base = d.html();
            d
        }
        fn html(&mut self) -> String {
            self.p.page(&self.page).unwrap().html(&self.frame, SerializeOpts { meta: true })
        }
        fn ops(&mut self, ops: Vec<Op>, who: &str) {
            if !ops.is_empty() {
                self.p.apply_ops(&self.page, &OpsRequest { frame: self.frame.clone(), rev: None, ops, mutation_id: None }, who).unwrap();
            }
        }
        fn id(&mut self, text: &str) -> String {
            let pg = self.p.page(&self.page).unwrap();
            pg.subtree(&self.frame).into_iter().find(|i| pg.node(i).is_some_and(|n| runs_text(&n.text) == text || n.name.as_deref() == Some(text))).unwrap()
        }
        /// The file edited to `file`: merged into the canvas, then compared.
        fn save(&mut self, file: &str) -> Vec<Conflict> {
            let now = self.html();
            let pg = self.p.page(&self.page).unwrap();
            let find = |p: &str, n: usize| pg.child_ids(Some(p)).into_iter().filter(|k| pg.node(k).is_some_and(|d| is_loose(&d))).nth(n);
            let m = merge(&self.base, file, &now, &find).unwrap();
            self.ops(m.ops, AGENT);
            m.conflicts
        }
    }

    const CARD: &str = r#"<div data-b-name="Card" style="padding: 16px; color: #111"><h1>Title</h1><p>Body</p><a title="a.example">Go</a></div>"#;

    #[test]
    fn an_edited_word_style_and_attribute_land_and_nothing_else_moves() {
        let mut d = Desk::new(CARD);
        let (card, title) = (d.id("Card"), d.id("Title"));
        d.ops(vec![Op::SetLink { ids: vec![title.clone()], link: Entries(vec![("go".into(), Some("back".into()))]) }], USER);
        let file = d.base.replace("Title", "Hello").replace("16px", "24px").replace("a.example", "b.example");
        assert!(d.save(&file).is_empty());
        let now = d.html();
        assert!(now.contains("Hello") && now.contains("24px") && now.contains("b.example"), "{now}");
        assert!(now.contains(&title) && now.contains(&card) && now.contains("data-b-go"), "ids and links stay: {now}");
    }

    #[test]
    fn an_unchanged_or_reindented_file_changes_nothing() {
        let mut d = Desk::new(CARD);
        let file = d.base.replace("><", ">\n  <");
        let now = d.html();
        let m = merge(&d.base, &file, &now, &|_, _| None).unwrap();
        assert_eq!(m, Merge::default());
        assert!(same(&file, &now));
        assert!(!same(&now.replace("</h1>", "</h1><i>new</i>"), &now));
    }

    #[test]
    fn work_on_the_canvas_is_kept_and_the_same_thing_twice_waits() {
        let mut d = Desk::new(CARD);
        let (card, body) = (d.id("Card"), d.id("Body"));
        d.ops(vec![Op::SetStyles { id: card, styles: Entries(vec![("color".into(), Some("red".into()))]) }, Op::SetText { id: body.clone(), text: Some("Mine".into()), runs: None }], USER);
        let file = d.base.replace("16px", "24px").replace("Body", "Theirs").replace("Title", "Hello");
        let c = d.save(&file);
        let now = d.html();
        assert!(now.contains("color: red") && now.contains("24px") && now.contains("Hello") && now.contains("Mine"), "{now}");
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].what.as_str(), c[0].file.as_str(), c[0].canvas.as_str()), ("text", "Theirs", "Mine"));
        d.ops(vec![c[0].op.clone()], AGENT);
        assert!(d.html().contains("Theirs"), "choosing the file applies its version");
    }

    #[test]
    fn new_removed_and_reordered_elements() {
        let mut d = Desk::new(CARD);
        let (title, body, go) = (d.id("Title"), d.id("Body"), d.id("Go"));
        let el = |s: &str, id: &str| { let a = s[..s.find(id).unwrap()].rfind('<').unwrap(); let tag = &s[a + 1..a + 2 + s[a + 1..].find(' ').unwrap() - 1]; let e = s[a..].find(&format!("</{tag}>")).unwrap() + a + tag.len() + 3; s[a..e].to_owned() };
        let (t, b, g) = (el(&d.base, &title), el(&d.base, &body), el(&d.base, &go));
        // The link first, a new paragraph, the title; the body is gone.
        let file = d.base.replace(&format!("{t}{b}{g}"), &format!("{g}<p>New</p>{t}"));
        assert_ne!(file, d.base);
        assert!(d.save(&file).is_empty());
        let now = d.html();
        let at = |s: &str| now.find(s).unwrap_or_else(|| panic!("{s} in {now}"));
        assert!(at("Go") < at("New") && at("New") < at("Title") && !now.contains("Body"), "{now}");
        assert!(now.contains(&title) && now.contains(&go));
    }

    #[test]
    fn a_wrapper_around_old_elements_keeps_them() {
        let mut d = Desk::new(CARD);
        let (title, body) = (d.id("Title"), d.id("Body"));
        let a = d.base.find("<h1").unwrap();
        let z = d.base.find("</p>").unwrap() + 4;
        let file = format!("{}<section style=\"gap: 8px\">{}</section>{}", &d.base[..a], &d.base[a..z], &d.base[z..]);
        assert!(d.save(&file).is_empty());
        let now = d.html();
        let s = now.find("<section").unwrap_or_else(|| panic!("{now}"));
        let e = now.find("</section>").unwrap();
        assert!(now[s..e].contains(&title) && now[s..e].contains(&body), "{now}");
        assert!(now[s..e].find("Title") < now[s..e].find("Body"));
    }

    #[test]
    fn text_beside_elements_is_found_by_its_place() {
        let mut d = Desk::new(r#"<div>Before<img alt="x" src="data:image/svg+xml;base64,PHN2Zy8+">After</div>"#);
        let file = d.base.replace("After", "Later");
        assert!(d.save(&file).is_empty());
        let now = d.html();
        assert!(now.contains("Before") && now.contains("Later") && !now.contains("After"), "{now}");
    }

    #[test]
    fn a_layer_removed_on_the_canvas_does_not_come_back_by_itself() {
        let mut d = Desk::new(CARD);
        let body = d.id("Body");
        d.ops(vec![Op::Delete { ids: vec![body.clone()] }], USER);
        let c = d.save(&d.base.clone().replace("Body", "Changed").replace("Title", "Hello"));
        let now = d.html();
        assert!(now.contains("Hello") && !now.contains("Changed"), "{now}");
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn a_file_that_lost_its_frame_is_refused() {
        let d = Desk::new(CARD);
        assert!(merge(&d.base, "<p>a</p><p>b</p>", &d.base, &|_, _| None).is_err());
        assert!(merge(&d.base, "<div><p>a</p></div>", &d.base, &|_, _| None).is_err());
    }

    #[test]
    fn a_copied_block_with_the_same_ids_becomes_a_new_one() {
        let mut d = Desk::new(CARD);
        let p = d.base[d.base.find("<p").unwrap()..d.base.find("</p>").unwrap() + 4].to_owned();
        let file = d.base.replace(&p, &format!("{p}{}", p.replace("Body", "Copy")));
        assert!(d.save(&file).is_empty());
        let now = d.html();
        assert!(now.find("Body") < now.find("Copy") && now.contains("Copy"), "{now}");
    }
}
