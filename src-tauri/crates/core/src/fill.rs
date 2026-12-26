// SPDX-License-Identifier: AGPL-3.0-only
//! Real content in a design (D-266): one card or row repeated for every row of data. A layer that
//! shows a field is linked `cell: "{{price}} a month"`, and the repeated layers `row:
//! <group>.<number>`, so filling again changes what is there instead of starting over.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use regex::Regex;

use crate::components::link;
use crate::model::{Kind, NodeData};
use crate::ops::{Entries, Op, OpsRequest, Position};
use crate::project::{Project, ProjectError, Result};

pub const MOST_ROWS: usize = 200;

pub type Row = BTreeMap<String, String>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filled {
    /// The layer of each row, in order.
    pub ids: Vec<String>,
    /// Layer name and what it shows.
    pub cells: Vec<(String, String)>,
    /// Fields no layer shows.
    pub unused: Vec<String>,
}

fn re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{\{\s*([^{}]+?)\s*\}\}").expect("a valid pattern"))
}

fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn field<'a>(name: &str, fields: &'a [String]) -> Option<&'a String> {
    fields.iter().find(|f| *f == name).or_else(|| fields.iter().find(|f| plain(f) == plain(name) && !plain(name).is_empty()))
}

fn show(cell: &str, row: &Row) -> String {
    re().replace_all(cell, |c: &regex::Captures| row.get(&c[1]).cloned().unwrap_or_default()).into_owned()
}

fn words(n: &NodeData) -> String {
    n.text.iter().map(|r| r.text.as_str()).collect()
}

fn is_img(n: &NodeData) -> bool {
    n.tag == "img"
}

impl Project {
    /// The layers that repeat with `id`, in order; just `id` when it was never filled.
    pub fn rows_of(&mut self, page_id: &str, id: &str) -> Result<Vec<String>> {
        let pg = self.page(page_id)?;
        let Some(node) = pg.node(id) else { return Err(ProjectError::Invalid(pg.missing(id))) };
        let Some(group) = link(&node, "row").and_then(|v| v.split_once('.')).map(|(g, _)| g.to_owned()) else { return Ok(vec![id.to_owned()]) };
        let parent = pg.parent(id).flatten();
        Ok(pg.child_ids(parent.as_deref()).into_iter().filter(|k| pg.node(k).is_some_and(|n| link(&n, "row").and_then(|v| v.split_once('.')).is_some_and(|(g, _)| g == group))).collect())
    }

    /// Repeats `id` (a card, a table row, a list item) once per row and fills it in. `map` says
    /// which layer shows which field, as a field name or a text with `{{field}}`; without it,
    /// layers whose name, or whose text, is a field's name take it, and what an earlier fill set
    /// stays. One step of undo.
    #[allow(clippy::too_many_arguments)]
    pub fn fill(&mut self, page_id: &str, id: &str, map: &[(String, String)], fields: &[String], rows: &[Row], source: Option<&str>, origin: &str) -> Result<Filled> {
        let bad = |m: String| Err(ProjectError::Invalid(m));
        if rows.is_empty() || rows.len() > MOST_ROWS {
            return bad(format!("fill with 1 to {MOST_ROWS} rows; this has {}", rows.len()));
        }
        let have = self.rows_of(page_id, id)?;
        let first = have[0].clone();
        let pg = self.page(page_id)?;
        let node = pg.node(&first).expect("listed above");
        if node.kind == Kind::Frame {
            return bad("fill repeats one element inside a frame, such as a card or a table row".into());
        }
        let frame = pg.frame_of(&first).unwrap_or_default();
        let tree = pg.subtree(&first);
        let nodes: Vec<NodeData> = tree.iter().filter_map(|i| pg.node(i)).collect();
        let shape = |ids: &[String]| ids.iter().filter_map(|i| pg.node(i)).map(|n| (n.tag, n.kind)).collect::<Vec<_>>();
        let form = shape(&tree);

        // What each layer shows: place in the subtree → pattern.
        let mut cells: BTreeMap<usize, String> = BTreeMap::new();
        for (i, n) in nodes.iter().enumerate() {
            let leaf = is_img(n) || !n.text.is_empty() || n.kind == Kind::Text;
            if let Some(c) = link(n, "cell") {
                cells.insert(i, c.to_owned());
            } else if leaf {
                let t = words(n);
                if re().is_match(&t) {
                    cells.insert(i, t);
                } else if map.is_empty()
                    && let Some(f) = n.name.as_deref().and_then(|x| field(x, fields)).or_else(|| field(t.trim(), fields))
                {
                    cells.insert(i, format!("{{{{{f}}}}}"));
                }
            }
        }
        for (layer, what) in map {
            let at = have.iter().find_map(|r| pg.subtree(r).iter().position(|x| x == layer)).or_else(|| nodes.iter().position(|n| n.name.as_deref().is_some_and(|x| plain(x) == plain(layer))));
            let Some(at) = at else { return bad(format!("map: no layer {layer:?} inside {id}")) };
            let leaf = nodes.get(at).is_some_and(|n| is_img(n) || pg.child_ids(Some(&n.id)).is_empty());
            if !leaf {
                return bad(format!("map: {layer:?} holds other layers; name the text or image inside it"));
            }
            cells.insert(at, if re().is_match(what) { what.clone() } else { format!("{{{{{what}}}}}") });
        }
        // Fields by their own spelling, and a word about one that is not there.
        for c in cells.values_mut() {
            let mut miss = None;
            let named = re().replace_all(c, |m: &regex::Captures| match field(&m[1], fields) {
                Some(f) => format!("{{{{{f}}}}}"),
                None => {
                    miss = Some(m[1].to_owned());
                    String::new()
                }
            });
            if let Some(m) = miss {
                return bad(format!("no field {m:?}; the data has {}", fields.join(", ")));
            }
            *c = named.into_owned();
        }
        if cells.is_empty() {
            return bad(format!("no layer in {id} is named like a field ({}); pass map", fields.join(", ")));
        }

        let group = link(&node, "row").and_then(|v| v.split_once('.')).map_or_else(|| crate::id::token(6), |(g, _)| g.to_owned());
        // Rows already there are kept when they still have the first one's shape.
        let (keep, mut drop): (Vec<String>, Vec<String>) = have.iter().cloned().partition(|r| shape(&pg.subtree(r)) == form);
        let keep: Vec<String> = keep.into_iter().enumerate().filter_map(|(i, r)| if i < rows.len() { Some(r) } else { drop.push(r); None }).collect();
        let old: HashMap<String, NodeData> = keep.iter().flat_map(|r| pg.subtree(r)).filter_map(|i| Some((i.clone(), pg.node(&i)?))).collect();
        let subtrees: Vec<Vec<String>> = keep.iter().map(|r| pg.subtree(r)).collect();
        let mut out = Filled {
            cells: cells.iter().map(|(i, c)| (nodes[*i].name.clone().unwrap_or_else(|| nodes[*i].tag.clone()), c.clone())).collect(),
            unused: fields.iter().filter(|f| !cells.values().any(|c| re().captures_iter(c).any(|m| m[1] == **f))).cloned().collect(),
            ids: keep.clone(),
        };

        let write = |ids: &[String], row: &Row, n: usize, before: Option<&HashMap<String, NodeData>>| {
            let mut ops = vec![Op::SetLink { ids: vec![ids[0].clone()], link: Entries(vec![("row".into(), Some(format!("{group}.{n}"))), ("rows".into(), if n == 1 { source.map(str::to_owned) } else { None })]) }];
            for (i, c) in &cells {
                let (id, text) = (ids[*i].clone(), show(c, row));
                let was = before.and_then(|b| b.get(&id)).unwrap_or(&nodes[*i]);
                if link(was, "cell") != Some(c.as_str()) {
                    ops.push(Op::SetLink { ids: vec![id.clone()], link: Entries(vec![("cell".into(), Some(c.clone()))]) });
                }
                if is_img(&nodes[*i]) {
                    ops.push(Op::SetAttributes { id, attributes: Entries(vec![("src".into(), Some(text))]) });
                } else if words(was) != text {
                    ops.push(Op::SetText { id, text: Some(text), runs: None });
                }
            }
            ops
        };
        let mut ops: Vec<Op> = Vec::new();
        for (n, ids) in subtrees.iter().enumerate() {
            ops.extend(write(ids, &rows[n], n + 1, Some(&old)));
        }
        if !drop.is_empty() {
            ops.push(Op::Delete { ids: drop });
        }
        let mut last = keep.last().cloned().unwrap_or(first.clone());
        self.as_one(page_id, origin, |p| {
            let send = |p: &mut Project, ops: Vec<Op>| p.apply_ops(page_id, &OpsRequest { frame: frame.clone(), rev: None, ops, mutation_id: None }, origin);
            send(p, ops)?;
            for (n, row) in rows.iter().enumerate().skip(keep.len()) {
                let r = send(p, vec![Op::Duplicate { id: first.clone(), position: Some(Position::After(last.clone())) }])?;
                let copies: HashMap<&str, &str> = r.id_map.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                let ids: Option<Vec<String>> = tree.iter().map(|i| copies.get(i.as_str()).map(|c| (*c).to_owned())).collect();
                let Some(ids) = ids else { return Err(ProjectError::Invalid("a copy came out unlike its original".into())) };
                send(p, write(&ids, row, n + 1, None))?;
                last = ids[0].clone();
                out.ids.push(last.clone());
            }
            Ok(())
        })?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FrameBox;

    const A: &str = "agent:a";

    fn row(p: &[(&str, &str)]) -> Row {
        p.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
    }

    #[test]
    fn one_card_becomes_a_row_each_and_fills_again() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "F").unwrap();
        let page = p.pages()[0].id.clone();
        let f = p.create_frame(&page, "user:local", None, FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
        let html = r#"<section><h2>Plans</h2><div data-b-name="Card" style="padding: 8px"><h3 data-b-name="Plan name">X</h3><p>{{price}} a month</p></div><footer>End</footer></section>"#;
        p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::InsertHtml { parent: f.clone(), html: html.into(), position: Position::Last }], mutation_id: None }, A).unwrap();
        let pg = p.page(&page).unwrap();
        let card = pg.subtree(&f).into_iter().find(|i| pg.node(i).unwrap().name.as_deref() == Some("Card")).unwrap();
        let fields = vec!["plan_name".to_owned(), "price".to_owned(), "sku".to_owned()];
        let rows = vec![row(&[("plan_name", "Solo"), ("price", "$9")]), row(&[("plan_name", "Team"), ("price", "$29")]), row(&[("plan_name", "Firm"), ("price", "$99")])];
        let before = p.html(&page, &f, true).unwrap();
        let r = p.fill(&page, &card, &[], &fields, &rows, Some("plans.csv"), A).unwrap();
        assert_eq!((r.ids.len(), r.unused.clone()), (3, vec!["sku".to_owned()]));
        let h = p.html(&page, &f, false).unwrap();
        let at = |s: &str| h.find(s).unwrap_or_else(|| panic!("{s} in {h}"));
        assert!(at("Solo") < at("$9 a month") && at("$9 a month") < at("Team") && at("Team") < at("$99 a month") && at("$99 a month") < at("End"));
        p.undo_latest(&page, "user:local").unwrap();
        assert_eq!(p.html(&page, &f, true).unwrap(), before, "one step");
        p.redo_latest(&page).unwrap();
        // Again from any row, with fewer rows and a new price: what is there is changed, not remade.
        let r2 = p.fill(&page, &r.ids[1], &[], &fields, &[row(&[("plan_name", "Solo"), ("price", "$12")]), rows[1].clone()], None, A).unwrap();
        assert_eq!(r2.ids, r.ids[..2].to_vec());
        let h = p.html(&page, &f, false).unwrap();
        assert!(h.contains("$12 a month") && !h.contains("Firm"));
        assert!(p.fill(&page, &card, &[("Plan name".into(), "colour".into())], &fields, &rows, None, A).unwrap_err().to_string().contains("plan_name, price, sku"));
    }
}
