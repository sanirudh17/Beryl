// SPDX-License-Identifier: AGPL-3.0-only
//! History on top of the CRDT (ARCHITECTURE §2.7, D-006, D-007):
//! - `diff`: field-level differences between two node snapshots (turn review, change grouping);
//! - `restore`: make the page equal a past snapshot as one *forward* transaction;
//! - `revert`: selectively undo what happened between two checkpoints (a turn, a comment),
//!   field by field, keeping every later edit that touched the same nodes;
//! - `repair`: after concurrent edits, put cycles and orphans back under their frame.

use crate::model::{self, NodeData};
use crate::page::{Changes, Page};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeSet, HashMap, HashSet};
use yrs::Map;

pub type Snapshot = HashMap<String, NodeData>;

/// How a change reads to a person (BUILD §11 change review).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Added,
    Removed,
    Text,
    Layout,
    Colour,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NodeChange {
    pub id: String,
    pub group: Group,
    /// Changed fields: `tag`, `text`, `parent`, `order`, `style.color`, `attrs.alt`…
    pub fields: Vec<String>,
}

const COLOUR_KEYS: &[&str] = &["color", "background", "background-color", "background-image", "border-color", "fill", "stroke", "opacity", "box-shadow", "outline-color", "text-decoration-color"];
const LAYOUT_PREFIXES: &[&str] = &[
    "width", "height", "min-", "max-", "padding", "margin", "gap", "row-gap", "column-gap", "display", "flex", "grid", "align", "justify", "place", "position", "top", "left", "right", "bottom", "inset", "order", "overflow", "aspect-ratio", "z-index",
];

fn keyed_diff(prefix: &str, a: &[(String, String)], b: &[(String, String)], out: &mut Vec<String>) {
    let keys: BTreeSet<&String> = a.iter().chain(b).map(|(k, _)| k).collect();
    for k in keys {
        let va = a.iter().find(|(x, _)| x == k).map(|(_, v)| v);
        let vb = b.iter().find(|(x, _)| x == k).map(|(_, v)| v);
        if va != vb {
            out.push(format!("{prefix}.{k}"));
        }
    }
}

/// The fields that differ between two versions of a node.
pub fn changed_fields(a: &NodeData, b: &NodeData) -> Vec<String> {
    let mut f = Vec::new();
    if a.kind != b.kind {
        f.push("kind".into());
    }
    if a.tag != b.tag {
        f.push("tag".into());
    }
    if a.parent != b.parent {
        f.push("parent".into());
    }
    if a.order != b.order {
        f.push("order".into());
    }
    if a.name != b.name {
        f.push("name".into());
    }
    if a.role != b.role {
        f.push("role".into());
    }
    if a.text != b.text {
        f.push("text".into());
    }
    if a.svg != b.svg {
        f.push("svg".into());
    }
    if a.hidden != b.hidden {
        f.push("hidden".into());
    }
    if a.locked != b.locked {
        f.push("locked".into());
    }
    if a.frame != b.frame {
        f.push("frame".into());
    }
    keyed_diff("attrs", &a.attrs, &b.attrs, &mut f);
    keyed_diff("style", &a.style, &b.style, &mut f);
    keyed_diff("mat", &a.mat, &b.mat, &mut f);
    keyed_diff("link", &a.link, &b.link, &mut f);
    f
}

fn group_of(fields: &[String]) -> Group {
    let style: Vec<&str> = fields.iter().filter_map(|f| f.strip_prefix("style.")).collect();
    if fields.iter().any(|f| f == "text") {
        Group::Text
    } else if fields.iter().any(|f| f == "parent" || f == "order" || f == "frame")
        || style.iter().any(|k| LAYOUT_PREFIXES.iter().any(|p| k.starts_with(p)))
    {
        Group::Layout
    } else if style.iter().any(|k| COLOUR_KEYS.contains(k)) || fields.iter().any(|f| f.starts_with("mat.")) {
        Group::Colour
    } else {
        Group::Other
    }
}

/// Every node that differs from `before` to `after`, sorted by id.
pub fn diff(before: &Snapshot, after: &Snapshot) -> Vec<NodeChange> {
    let ids: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let mut out = Vec::new();
    for id in ids {
        match (before.get(id), after.get(id)) {
            (None, Some(_)) => out.push(NodeChange { id: id.clone(), group: Group::Added, fields: vec![] }),
            (Some(_), None) => out.push(NodeChange { id: id.clone(), group: Group::Removed, fields: vec![] }),
            (Some(a), Some(b)) => {
                let fields = changed_fields(a, b);
                if !fields.is_empty() {
                    out.push(NodeChange { id: id.clone(), group: group_of(&fields), fields });
                }
            }
            (None, None) => {}
        }
    }
    out
}

/// Makes the page equal `target`, as one new transaction (history is never rewritten).
pub fn restore(page: &mut Page, target: &Snapshot, origin: &str) -> Changes {
    let now = page.snapshot();
    let ((), ch) = page.write(origin, |txn, nodes| {
        for id in now.keys() {
            if !target.contains_key(id) {
                nodes.remove(txn, id);
            }
        }
        let mut ids: Vec<&String> = target.keys().collect();
        ids.sort();
        for id in ids {
            let t = &target[id];
            if now.get(id) != Some(t) {
                model::overwrite_node(txn, nodes, t);
            }
        }
    });
    let mut ch = ch;
    merge(&mut ch, repair(page, "system:repair"));
    ch
}

fn merge(a: &mut Changes, b: Changes) {
    for id in b.put {
        if !a.put.contains(&id) {
            a.put.push(id);
        }
    }
    for id in b.del {
        a.put.retain(|x| *x != id);
        if !a.del.contains(&id) {
            a.del.push(id);
        }
    }
    for (f, r) in b.frames {
        a.frames.retain(|(x, _)| *x != f);
        a.frames.push((f, r));
    }
}

/// Both sides' fields that changed since `base` to different values.
fn clashing(base: &NodeData, draft: &NodeData, page: &NodeData) -> Vec<String> {
    let ours = changed_fields(base, page);
    let apart = changed_fields(draft, page);
    changed_fields(base, draft).into_iter().filter(|f| ours.contains(f) && apart.contains(f)).collect()
}

fn under(snap: &Snapshot, top: &str) -> Vec<String> {
    let mut out = vec![top.to_owned()];
    let mut i = 0;
    while i < out.len() {
        let p = out[i].clone();
        let mut kids: Vec<&NodeData> = snap.values().filter(|n| n.parent.as_deref() == Some(p.as_str())).collect();
        kids.sort_by(|a, b| a.order.cmp(&b.order));
        out.extend(kids.into_iter().map(|n| n.id.clone()).filter(|k| k != top));
        if out.len() > snap.len() {
            break;
        }
        i += 1;
    }
    out
}

/// The layers `from` lost since `base`, by the topmost of each lost branch.
fn lost(base: &Snapshot, from: &Snapshot) -> Vec<String> {
    let gone = |id: &str| base.contains_key(id) && !from.contains_key(id);
    let mut v: Vec<String> = base.values().filter(|n| gone(&n.id) && !n.parent.as_deref().is_some_and(gone)).map(|n| n.id.clone()).collect();
    v.sort();
    v
}

/// Where a draft and its page disagree (D-247): the layer, the fields both changed, and which side
/// deleted it. A deletion clashes when the other side changed or added anything in that branch.
pub fn conflicts(base: &Snapshot, draft: &Snapshot, page: &Snapshot) -> Vec<(String, Vec<String>, Option<&'static str>)> {
    let mut out = Vec::new();
    for (gone_from, other, side) in [(draft, page, "draft"), (page, draft, "page")] {
        for top in lost(base, gone_from) {
            if other.contains_key(&top) && under(other, &top).iter().any(|id| other.get(id) != base.get(id)) {
                out.push((top, Vec::new(), Some(side)));
            }
        }
    }
    let mut ids: Vec<&String> = base.keys().collect();
    ids.sort();
    for id in ids {
        if let (Some(d), Some(p)) = (draft.get(id), page.get(id)) {
            let f = clashing(&base[id], d, p);
            if !f.is_empty() {
                out.push((id.clone(), f, None));
            }
        }
    }
    out
}

/// Merges a draft into the page it was copied from: every field only the draft changed is taken,
/// everything the page changed since stays, and `take` names the conflicts the draft wins.
pub fn merge_draft(page: &mut Page, base: &Snapshot, draft: &Snapshot, take: &HashSet<&str>, origin: &str) -> Changes {
    let now = page.snapshot();
    let clash = conflicts(base, draft, &now);
    let mut remove: BTreeSet<String> = BTreeSet::new();
    let mut put: std::collections::BTreeMap<String, NodeData> = Default::default();
    // Branches the draft deleted go, unless the page changed them and wins.
    for top in lost(base, draft) {
        let kept = clash.iter().any(|(id, _, side)| *id == top && *side == Some("draft")) && !take.contains(top.as_str());
        if !kept && now.contains_key(&top) {
            // A layer the draft moved out of the branch lives on.
            remove.extend(under(&now, &top).into_iter().filter(|id| !draft.contains_key(id)));
        }
    }
    // Branches the page deleted stay deleted, unless the draft changed them and wins.
    let mut dead: HashSet<String> = HashSet::new();
    for top in lost(base, &now) {
        let branch = under(draft, &top);
        if take.contains(top.as_str()) && draft.contains_key(&top) {
            for id in branch {
                if !now.contains_key(&id) {
                    put.insert(id.clone(), draft[&id].clone());
                }
            }
        } else {
            dead.extend(branch);
        }
    }
    for c in diff(base, draft) {
        let Some(d) = draft.get(&c.id) else { continue };
        match (base.get(&c.id), now.get(&c.id)) {
            // Added in the draft; not into a branch the page deleted.
            (None, None) if !dead.contains(&c.id) => {
                put.insert(c.id.clone(), d.clone());
            }
            (Some(b), Some(cur)) => {
                // Reverting from base to draft: what still holds the base's value takes the draft's.
                let mut n = blend(cur, d, b);
                if take.contains(c.id.as_str()) {
                    // The draft wins: its own changes, over whatever the page did to those fields.
                    let same = blend(b, d, b);
                    for f in clashing(b, d, cur) {
                        copy_field(&mut n, &same, &f);
                    }
                }
                if n != *cur {
                    put.insert(c.id.clone(), n);
                }
            }
            _ => {}
        }
    }
    let ((), mut ch) = page.write(origin, |txn, nodes| {
        for id in &remove {
            nodes.remove(txn, id);
        }
        for (id, n) in &put {
            if now.contains_key(id) {
                model::overwrite_node(txn, nodes, n);
            } else {
                model::write_node(txn, nodes, n);
            }
        }
    });
    merge(&mut ch, repair(page, "system:repair"));
    ch
}

/// Sets one field named as `changed_fields` names it to `from`'s value.
fn copy_field(n: &mut NodeData, from: &NodeData, field: &str) {
    fn keyed(to: &mut Vec<(String, String)>, from: &[(String, String)], k: &str) {
        match (to.iter().position(|(x, _)| x == k), from.iter().find(|(x, _)| x == k)) {
            (Some(i), Some((_, v))) => to[i].1 = v.clone(),
            (Some(i), None) => {
                to.remove(i);
            }
            (None, Some(kv)) => to.push(kv.clone()),
            (None, None) => {}
        }
    }
    if let Some((group, k)) = field.split_once('.') {
        match group {
            "attrs" => keyed(&mut n.attrs, &from.attrs, k),
            "style" => keyed(&mut n.style, &from.style, k),
            "mat" => keyed(&mut n.mat, &from.mat, k),
            "link" => keyed(&mut n.link, &from.link, k),
            _ => {}
        }
        return;
    }
    match field {
        "kind" => n.kind = from.kind,
        "tag" => n.tag = from.tag.clone(),
        "parent" => {
            n.parent = from.parent.clone();
            n.root = from.root.clone();
            n.order = from.order.clone();
        }
        "order" => n.order = from.order.clone(),
        "name" => n.name = from.name.clone(),
        "role" => n.role = from.role.clone(),
        "text" => n.text = from.text.clone(),
        "svg" => n.svg = from.svg.clone(),
        "hidden" => n.hidden = from.hidden,
        "locked" => n.locked = from.locked,
        "frame" => n.frame = from.frame,
        _ => {}
    }
}

fn pick<T: Clone + PartialEq>(cur: &T, before: &T, after: &T) -> T {
    // Only fields still holding what the reverted span wrote go back.
    if cur == after { before.clone() } else { cur.clone() }
}

fn pick_keyed(cur: &[(String, String)], before: &[(String, String)], after: &[(String, String)]) -> Vec<(String, String)> {
    let get = |l: &[(String, String)], k: &str| l.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
    let keys: Vec<String> = {
        let mut seen = Vec::new();
        for (k, _) in cur.iter().chain(before).chain(after) {
            if !seen.contains(k) {
                seen.push(k.clone());
            }
        }
        seen
    };
    let mut out = Vec::new();
    for k in keys {
        let v = pick(&get(cur, &k), &get(before, &k), &get(after, &k));
        if let Some(v) = v {
            out.push((k, v));
        }
    }
    // Keep the current declaration order where it exists, then the restored ones.
    out.sort_by_key(|(k, _)| cur.iter().position(|(x, _)| x == k).or_else(|| before.iter().position(|(x, _)| x == k).map(|p| p + cur.len())));
    out
}

/// `cur` with every field that still holds `after`'s value taken from `before`.
fn blend(cur: &NodeData, before: &NodeData, after: &NodeData) -> NodeData {
    let (b, a) = (before, after);
    let mut n = cur.clone();
    n.kind = pick(&cur.kind, &b.kind, &a.kind);
    n.tag = pick(&cur.tag, &b.tag, &a.tag);
    n.parent = pick(&cur.parent, &b.parent, &a.parent);
    n.root = pick(&cur.root, &b.root, &a.root);
    n.order = pick(&cur.order, &b.order, &a.order);
    n.name = pick(&cur.name, &b.name, &a.name);
    n.role = pick(&cur.role, &b.role, &a.role);
    n.text = pick(&cur.text, &b.text, &a.text);
    n.svg = pick(&cur.svg, &b.svg, &a.svg);
    n.hidden = pick(&cur.hidden, &b.hidden, &a.hidden);
    n.locked = pick(&cur.locked, &b.locked, &a.locked);
    n.frame = pick(&cur.frame, &b.frame, &a.frame);
    n.attrs = pick_keyed(&cur.attrs, &b.attrs, &a.attrs);
    n.style = pick_keyed(&cur.style, &b.style, &a.style);
    n.mat = pick_keyed(&cur.mat, &b.mat, &a.mat);
    n.link = pick_keyed(&cur.link, &b.link, &a.link);
    n
}

/// Reverts the changes between `before` and `after` (a turn's or a comment's checkpoints),
/// keeping everything changed since by anyone else (selective undo).
pub fn revert(page: &mut Page, before: &Snapshot, after: &Snapshot, origin: &str) -> Changes {
    let now = page.snapshot();
    let changes = diff(before, after);
    let ((), ch) = page.write(origin, |txn, nodes| {
        for c in &changes {
            let cur = now.get(&c.id);
            match c.group {
                Group::Added => {
                    if cur.is_some() {
                        nodes.remove(txn, &c.id);
                    }
                }
                Group::Removed => {
                    if cur.is_none() {
                        model::write_node(txn, nodes, &before[&c.id]);
                    }
                }
                _ => {
                    let (Some(cur), b, a) = (cur, &before[&c.id], &after[&c.id]) else { continue };
                    let n = blend(cur, b, a);
                    if n != *cur {
                        model::overwrite_node(txn, nodes, &n);
                    }
                }
            }
        }
    });
    let mut ch = ch;
    merge(&mut ch, repair(page, "system:repair"));
    ch
}

/// Finds cycles and orphans and fixes them deterministically, so every peer converges:
/// - an orphan (its parent is gone) goes back under its frame, or is removed with its frame;
/// - in a cycle, the node with the greatest id is cut out and put back under its frame.
///
/// A repaired node keeps its order key, so peers that repair independently write equal values.
pub fn repair(page: &mut Page, origin: &str) -> Changes {
    let ids = page.all_ids();
    let mut moves: Vec<(String, String)> = Vec::new(); // node → new parent (its frame)
    let mut deletes: BTreeSet<String> = BTreeSet::new();
    let mut in_cycle_done: BTreeSet<String> = BTreeSet::new();
    let root_of = |page: &Page, id: &str| -> Option<String> {
        page.node(id).and_then(|n| n.root).filter(|r| page.kind(r) == Some(model::Kind::Frame) && r != id)
    };
    for id in &ids {
        if page.kind(id) == Some(model::Kind::Frame) {
            continue;
        }
        let Some(Some(parent)) = page.parent(id) else {
            // A non-frame without a parent: put it under its frame.
            match root_of(page, id) {
                Some(r) => moves.push((id.clone(), r)),
                None => {
                    deletes.insert(id.clone());
                }
            }
            continue;
        };
        if !page.exists(&parent) {
            match root_of(page, id) {
                Some(r) => moves.push((id.clone(), r)),
                None => {
                    deletes.extend(page.subtree(id));
                }
            }
            continue;
        }
        // Cycle check: walk up until a frame, a missing parent, or back to a seen node.
        let mut seen: Vec<String> = vec![id.clone()];
        let mut cur = parent;
        loop {
            if let Some(pos) = seen.iter().position(|s| *s == cur) {
                let cycle: BTreeSet<String> = seen[pos..].iter().cloned().collect();
                if cycle.contains(id) && cycle.iter().all(|c| !in_cycle_done.contains(c)) {
                    let loser = cycle.iter().next_back().expect("non-empty").clone();
                    in_cycle_done.extend(cycle.iter().cloned());
                    match root_of(page, &loser) {
                        Some(r) => moves.push((loser, r)),
                        None => {
                            for c in &cycle {
                                deletes.extend(page.subtree(c));
                                deletes.insert(c.clone());
                            }
                        }
                    }
                }
                break;
            }
            seen.push(cur.clone());
            match page.parent(&cur) {
                Some(Some(p)) if page.exists(&p) => cur = p,
                _ => break,
            }
        }
    }
    if moves.is_empty() && deletes.is_empty() {
        return Changes::default();
    }
    let ((), ch) = page.write(origin, |txn, nodes| {
        for (id, parent) in &moves {
            if deletes.contains(id) {
                continue;
            }
            if let Some(m) = model::node_map(txn, nodes, id) {
                model::set_str(txn, &m, model::f::PARENT, Some(parent));
            }
        }
        for id in &deletes {
            nodes.remove(txn, id);
        }
    });
    ch
}

/// True when every non-frame node reaches a frame through existing parents.
pub fn is_well_formed(page: &Page) -> bool {
    page.all_ids().iter().all(|id| page.kind(id) == Some(model::Kind::Frame) || page.frame_of(id).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FrameBox;
    use crate::ops::{Entries, NoClaims, Op, OpsRequest, Position, apply_ops};

    fn op(p: &mut Page, f: &str, origin: &str, ops: Vec<Op>) -> crate::ops::OpsResult {
        apply_ops(p, &OpsRequest { frame: f.into(), rev: None, ops, mutation_id: None }, origin, crate::page::author_of(origin), &NoClaims).unwrap()
    }

    #[test]
    fn revert_undoes_a_turn_but_keeps_later_edits() {
        let mut p = Page::new("p");
        let (f, _) = p.create_frame("user:local", None, FrameBox::default());
        let r = op(&mut p, &f, "user:local", vec![Op::InsertHtml { parent: f.clone(), html: "<div>a</div><p>b</p>".into(), position: Position::Last }]);
        let (div, para) = (r.created[0].clone(), r.created[1].clone());
        let before = p.snapshot();
        // The turn: restyles both and adds a node.
        op(&mut p, &f, "agent:s/turn:1", vec![
            Op::SetStyles { id: div.clone(), styles: Entries::from([("color", Some("red")), ("padding", Some("4px"))]) },
            Op::SetStyles { id: para.clone(), styles: Entries::from([("color", Some("red"))]) },
            Op::InsertHtml { parent: f.clone(), html: "<span>new</span>".into(), position: Position::Last },
        ]);
        let after = p.snapshot();
        // Later, the user changes the div's colour again.
        op(&mut p, &f, "user:local", vec![Op::SetStyles { id: div.clone(), styles: Entries::from([("color", Some("green"))]) }]);
        revert(&mut p, &before, &after, "system:revert");
        let d = p.node(&div).unwrap();
        assert_eq!(d.style, vec![("color".into(), "green".into())], "user's later colour kept, turn's padding gone");
        assert!(p.node(&para).unwrap().style.is_empty());
        assert_eq!(p.child_ids(Some(&f)), vec![div, para]);
    }

    #[test]
    fn restore_is_a_forward_transaction() {
        let mut p = Page::new("p");
        let (f, _) = p.create_frame("user:local", None, FrameBox::default());
        op(&mut p, &f, "user:local", vec![Op::InsertHtml { parent: f.clone(), html: "<div>a</div>".into(), position: Position::Last }]);
        let snap = p.snapshot();
        let html = p.html(&f, Default::default());
        op(&mut p, &f, "agent:s/turn:1", vec![Op::InsertHtml { parent: f.clone(), html: "<p>b</p>".into(), position: Position::First }]);
        restore(&mut p, &snap, "system:restore");
        assert_eq!(p.html(&f, Default::default()), html);
    }

    #[test]
    fn diff_groups_changes() {
        let mut p = Page::new("p");
        let (f, _) = p.create_frame("user:local", None, FrameBox::default());
        let r = op(&mut p, &f, "user:local", vec![Op::InsertHtml { parent: f.clone(), html: "<div>a</div><p>b</p><h1>c</h1>".into(), position: Position::Last }]);
        let a = p.snapshot();
        op(&mut p, &f, "user:local", vec![
            Op::SetText { id: r.created[0].clone(), text: Some("A".into()), runs: None },
            Op::SetStyles { id: r.created[1].clone(), styles: Entries::from([("color", Some("red"))]) },
            Op::SetStyles { id: r.created[2].clone(), styles: Entries::from([("padding", Some("1px"))]) },
        ]);
        let groups: Vec<Group> = diff(&a, &p.snapshot()).into_iter().map(|c| c.group).collect();
        let mut g = groups.clone();
        g.sort();
        assert_eq!(g, vec![Group::Text, Group::Layout, Group::Colour]);
    }
}
