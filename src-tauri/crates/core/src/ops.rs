// SPDX-License-Identifier: AGPL-3.0-only
//! `apply_ops` (ARCHITECTURE §3, BUILD §7 rule 4): one batch, one transaction, all or nothing.
//!
//! yrs transactions cannot be rolled back, so a batch runs twice over a structural simulation of
//! the page: the first pass checks every op (ids, positions, cycles, CSS, attributes) and parses
//! every fragment; only when all of them pass does the second pass write, in one transaction,
//! a list of actions that can no longer fail. A refusal names `ops[i]` and writes nothing.
//! Results are deltas only: changed, created and deleted ids, the idMap, dropped and conflicts.

use crate::css;
use crate::html::{self, NodeTree};
use crate::model::{self, Kind, NodeData, Run, TEXT_RUN_TAG};
use crate::order;
use crate::page::{Page, TreeLine};
use crate::sanitize::{self, VOID_TAGS};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use specta::Type;
use std::collections::{HashMap, HashSet};
use yrs::{Map, MapRef, TransactionMut};

/// An ordered `name → value | null` object. `null` removes the entry. Order is kept as written,
/// so declarations land in the order the agent meant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entries(pub Vec<(String, Option<String>)>);

impl Serialize for Entries {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Entries;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object of strings or nulls")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries, A::Error> {
                let mut out = Vec::new();
                while let Some((k, v)) = map.next_entry::<String, Option<serde_json::Value>>()? {
                    let v = match v {
                        None | Some(serde_json::Value::Null) => None,
                        Some(serde_json::Value::String(s)) => Some(s),
                        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
                        Some(serde_json::Value::Bool(b)) => Some(b.to_string()),
                        Some(_) => return Err(serde::de::Error::custom(format!("{k}: expected a string or null"))),
                    };
                    out.push((k, v));
                }
                Ok(Entries(out))
            }
        }
        d.deserialize_map(V)
    }
}

impl Type for Entries {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <HashMap<String, Option<String>> as Type>::definition(types)
    }
}

impl<const N: usize> From<[(&str, Option<&str>); N]> for Entries {
    fn from(a: [(&str, Option<&str>); N]) -> Self {
        Entries(a.iter().map(|(k, v)| ((*k).to_owned(), v.map(str::to_owned))).collect())
    }
}

/// Where a node goes among its new siblings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    First,
    #[default]
    Last,
    Before(String),
    After(String),
    Index(u32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    SetStyles {
        id: String,
        styles: Entries,
    },
    /// Plain `text` (newlines become line breaks) or formatted `runs`.
    SetText {
        id: String,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        runs: Option<Vec<Run>>,
    },
    SetAttributes {
        id: String,
        attributes: Entries,
    },
    InsertHtml {
        parent: String,
        html: String,
        #[serde(default)]
        position: Position,
    },
    ReplaceHtml {
        id: String,
        html: String,
    },
    /// Reorders among the current siblings.
    Move {
        id: String,
        position: Position,
    },
    Reparent {
        id: String,
        parent: String,
        #[serde(default)]
        position: Position,
    },
    /// Copies a subtree (after the original by default); returns its idMap.
    Duplicate {
        id: String,
        #[serde(default)]
        position: Option<Position>,
    },
    Delete {
        ids: Vec<String>,
    },
    Rename {
        id: String,
        name: Option<String>,
    },
    SetRole {
        id: String,
        role: Option<String>,
    },
    SetFlags {
        id: String,
        #[serde(default)]
        hidden: Option<bool>,
        #[serde(default)]
        locked: Option<bool>,
    },
    /// Sets `property: var(--token)`.
    ApplyToken {
        id: String,
        property: String,
        token: String,
    },
    SetMaterial {
        ids: Vec<String>,
        material: Entries,
    },
    /// Links (D-156, D-162): `screen`, `theme` (`light` | `dark`) and `taste` on frames, `slot` on
    /// a layer inside a main component; prototyping: `go` (a frame id or `back`), `go-anim`
    /// (instant, dissolve, slide-left/right/up/down, push-left/right) and `go-ms` on a layer;
    /// `approval` (approved, changes, review) and `mirrors` (`on`: show at every screen) on a
    /// frame; `bp-<width>` (`"font-size: 28px; padding: 16px"`) on a layer for frames that wide or
    /// narrower. `null` clears one.
    SetLink {
        ids: Vec<String>,
        link: Entries,
    },
}

impl Op {
    fn name(&self) -> &'static str {
        match self {
            Op::SetStyles { .. } => "set_styles",
            Op::SetText { .. } => "set_text",
            Op::SetAttributes { .. } => "set_attributes",
            Op::InsertHtml { .. } => "insert_html",
            Op::ReplaceHtml { .. } => "replace_html",
            Op::Move { .. } => "move",
            Op::Reparent { .. } => "reparent",
            Op::Duplicate { .. } => "duplicate",
            Op::Delete { .. } => "delete",
            Op::Rename { .. } => "rename",
            Op::SetRole { .. } => "set_role",
            Op::SetFlags { .. } => "set_flags",
            Op::ApplyToken { .. } => "apply_token",
            Op::SetMaterial { .. } => "set_material",
            Op::SetLink { .. } => "set_link",
        }
    }

    /// Ops that commute with edits to other nodes (Synara: lands on latest, keeps what it does
    /// not touch). Structural ops need the revision they read.
    fn commutative(&self) -> bool {
        !matches!(
            self,
            Op::InsertHtml { .. } | Op::ReplaceHtml { .. } | Op::Move { .. } | Op::Reparent { .. } | Op::Duplicate { .. } | Op::Delete { .. }
        )
    }

    /// The existing nodes this op touches (for frame scoping, claims and conflicts).
    fn targets(&self) -> Vec<&str> {
        match self {
            Op::SetStyles { id, .. }
            | Op::SetText { id, .. }
            | Op::SetAttributes { id, .. }
            | Op::ReplaceHtml { id, .. }
            | Op::Move { id, .. }
            | Op::Duplicate { id, .. }
            | Op::Rename { id, .. }
            | Op::SetRole { id, .. }
            | Op::SetFlags { id, .. }
            | Op::ApplyToken { id, .. } => vec![id.as_str()],
            Op::InsertHtml { parent, .. } => vec![parent.as_str()],
            Op::Reparent { id, parent, .. } => vec![id.as_str(), parent.as_str()],
            Op::Delete { ids } | Op::SetMaterial { ids, .. } | Op::SetLink { ids, .. } => {
                ids.iter().map(String::as_str).collect()
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpsRequest {
    pub frame: String,
    /// The frame revision the caller read; stale structural writes conflict.
    #[serde(default)]
    #[specta(type = Option<f64>)]
    pub rev: Option<u64>,
    pub ops: Vec<Op>,
    /// Retried requests with the same id return the first result (10 minutes).
    #[serde(default)]
    pub mutation_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub op: u32,
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpsResult {
    pub applied: bool,
    #[specta(type = f64)]
    pub rev: u64,
    pub changed: Vec<String>,
    pub created: Vec<String>,
    pub deleted: Vec<String>,
    /// Original id → copy (duplicate), or the id an insert asked for → the id it got.
    pub id_map: Vec<(String, String)>,
    pub dropped: Vec<String>,
    pub warnings: Vec<String>,
    pub conflicts: Vec<Conflict>,
    /// On conflict: the frame's fresh outline, so the caller can re-read and retry.
    pub fresh: Vec<TreeLine>,
    /// True when this result is a replay of an earlier request with the same mutation id.
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("ops[{op}] ({kind}): {message}")]
pub struct OpsError {
    /// Index of the refused op; -1 for the request itself.
    pub op: i32,
    pub kind: String,
    pub message: String,
}

fn refuse(i: usize, op: &Op, message: impl Into<String>) -> OpsError {
    OpsError { op: i as i32, kind: op.name().into(), message: message.into() }
}

/// Who may write where: claims held on nodes (ARCHITECTURE §2.5).
pub trait Claims {
    /// The owner holding a claim on exactly this node, if any.
    fn owner(&self, id: &str) -> Option<String>;
}

pub struct NoClaims;
impl Claims for NoClaims {
    fn owner(&self, _: &str) -> Option<String> {
        None
    }
}

// ---------- simulation ----------

#[derive(Debug, Clone)]
struct SimNode {
    kind: Kind,
    tag: String,
    parent: Option<String>,
    order: String,
}

struct Sim<'p> {
    page: &'p Page,
    over: HashMap<String, Option<SimNode>>,
    kids: HashMap<String, Vec<(String, String)>>,
}

impl<'p> Sim<'p> {
    fn new(page: &'p Page) -> Self {
        Sim { page, over: HashMap::new(), kids: HashMap::new() }
    }

    fn get(&self, id: &str) -> Option<SimNode> {
        if let Some(o) = self.over.get(id) {
            return o.clone();
        }
        Some(SimNode {
            kind: self.page.kind(id)?,
            tag: self.page.tag(id)?.to_owned(),
            parent: self.page.parent(id)?,
            order: self.page.order(id)?.to_owned(),
        })
    }

    fn exists(&self, id: &str) -> bool {
        self.get(id).is_some()
    }

    fn kids(&mut self, parent: &str) -> &mut Vec<(String, String)> {
        let page = self.page;
        self.kids.entry(parent.to_owned()).or_insert_with(|| page.child_orders(Some(parent)))
    }

    fn child_ids(&mut self, parent: &str) -> Vec<String> {
        self.kids(parent).iter().map(|(_, id)| id.clone()).collect()
    }

    fn subtree(&mut self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![id.to_owned()];
        while let Some(n) = stack.pop() {
            let kids = self.child_ids(&n);
            for c in kids.into_iter().rev() {
                stack.push(c);
            }
            out.push(n);
        }
        out
    }

    fn frame_of(&self, id: &str) -> Option<String> {
        let mut cur = id.to_owned();
        for _ in 0..512 {
            let n = self.get(&cur)?;
            match n.parent {
                None => return (n.kind == Kind::Frame).then_some(cur),
                Some(p) => cur = p,
            }
        }
        None
    }

    fn is_ancestor(&self, anc: &str, of: &str) -> bool {
        let mut cur = Some(of.to_owned());
        for _ in 0..512 {
            match cur {
                Some(c) if c == anc => return true,
                Some(c) => cur = self.get(&c).and_then(|n| n.parent),
                None => return false,
            }
        }
        false
    }

    /// An order key for `pos` among `parent`'s children, ignoring `moving`.
    fn order_at(&mut self, parent: &str, pos: &Position, moving: Option<&str>) -> Result<String, String> {
        let list: Vec<(String, String)> =
            self.kids(parent).iter().filter(|(_, id)| Some(id.as_str()) != moving).cloned().collect();
        let idx = match pos {
            Position::First => 0,
            Position::Last => list.len(),
            Position::Index(i) => (*i as usize).min(list.len()),
            Position::Before(s) | Position::After(s) => {
                let i = list
                    .iter()
                    .position(|(_, id)| id == s)
                    .ok_or_else(|| format!("{s} is not a child of {parent}"))?;
                if matches!(pos, Position::After(_)) { i + 1 } else { i }
            }
        };
        let a = idx.checked_sub(1).map(|i| list[i].0.as_str());
        let b = list.get(idx).map(|(o, _)| o.as_str());
        Ok(order::between_jittered(a, b))
    }

    fn place(&mut self, id: &str, node: SimNode) {
        if let Some(old) = self.get(id)
            && let Some(p) = &old.parent
        {
            self.kids(p).retain(|(_, c)| c != id);
        }
        if let Some(p) = node.parent.clone() {
            let k = self.kids(&p);
            let at = k.partition_point(|(o, c)| (o.as_str(), c.as_str()) < (node.order.as_str(), id));
            k.insert(at, (node.order.clone(), id.to_owned()));
        }
        self.over.insert(id.to_owned(), Some(node));
    }

    fn remove(&mut self, id: &str) {
        for n in self.subtree(id) {
            if let Some(old) = self.get(&n)
                && let Some(p) = &old.parent
            {
                self.kids(p).retain(|(_, c)| *c != n);
            }
            self.over.insert(n.clone(), None);
            self.kids.insert(n, Vec::new());
        }
    }
}

// ---------- actions ----------

enum Act {
    Create(Box<NodeData>),
    Copy { from: String, id: String, parent: String, root: String, order: String },
    Place { id: String, parent: String, root: String, order: String },
    Style { id: String, k: String, v: Option<String> },
    Attr { id: String, k: String, v: Option<String> },
    Runs { id: String, runs: Vec<Run>, kind: bool },
    Name { id: String, v: Option<String> },
    Role { id: String, v: Option<String> },
    Flag { id: String, k: &'static str, v: bool },
    Mat { id: String, k: String, v: Option<String> },
    Link { id: String, k: String, v: Option<String> },
    Delete(String),
}

fn run_acts(txn: &mut TransactionMut, nodes: &MapRef, acts: &[Act]) {
    use model::f;
    let map = |txn: &TransactionMut, id: &str| model::node_map(txn, nodes, id);
    for a in acts {
        match a {
            Act::Create(n) => model::write_node(txn, nodes, n),
            Act::Copy { from, id, parent, root, order } => {
                if let Some(mut n) = model::read_node(txn, nodes, from) {
                    n.id = id.clone();
                    n.parent = Some(parent.clone());
                    n.root = Some(root.clone());
                    n.order = order.clone();
                    model::write_node(txn, nodes, &n);
                }
            }
            Act::Place { id, parent, root, order } => {
                if let Some(m) = map(txn, id) {
                    model::set_str(txn, &m, f::PARENT, Some(parent));
                    model::set_str(txn, &m, f::ROOT, Some(root));
                    model::set_str(txn, &m, f::ORDER, Some(order));
                }
            }
            Act::Style { id, k, v } => {
                if let Some(m) = map(txn, id) {
                    model::set_style(txn, &m, k, v.as_deref());
                }
            }
            Act::Attr { id, k, v } => {
                if let Some(m) = map(txn, id) {
                    model::set_attr(txn, &m, k, v.as_deref());
                }
            }
            Act::Runs { id, runs, kind } => {
                if let Some(m) = map(txn, id) {
                    if *kind {
                        model::set_str(txn, &m, f::KIND, Some(Kind::Text.as_str()));
                    }
                    model::set_runs(txn, &m, runs);
                }
            }
            Act::Name { id, v } => {
                if let Some(m) = map(txn, id) {
                    model::set_str(txn, &m, f::NAME, v.as_deref());
                }
            }
            Act::Role { id, v } => {
                if let Some(m) = map(txn, id) {
                    model::set_str(txn, &m, f::ROLE, v.as_deref());
                }
            }
            Act::Flag { id, k, v } => {
                if let Some(m) = map(txn, id) {
                    model::set_flag(txn, &m, k, *v);
                }
            }
            Act::Mat { id, k, v } => {
                if let Some(m) = map(txn, id) {
                    model::set_mat(txn, &m, k, v.as_deref());
                }
            }
            Act::Link { id, k, v } => {
                if let Some(m) = map(txn, id) {
                    model::set_link(txn, &m, k, v.as_deref());
                }
            }
            Act::Delete(id) => {
                nodes.remove(txn, id);
            }
        }
    }
}

/// Plain text → runs (`\n` → line break).
pub fn text_runs(text: &str) -> Vec<Run> {
    let mut runs = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            runs.push(Run { br: true, ..Run::default() });
        }
        runs.push(Run::plain(line));
    }
    model::normalize_runs(runs)
}

fn token_ok(t: &str) -> bool {
    let t = t.strip_prefix("--").unwrap_or(t);
    !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn holds_children(n: &SimNode) -> Result<(), String> {
    match n.kind {
        Kind::Text => Err("it is a text layer; change its text with set_text, or to put an icon or element beside the text, replace_html it with markup that keeps the text".into()),
        Kind::Svg => Err("it is an SVG; replace it with replace_html".into()),
        _ if VOID_TAGS.contains(&n.tag.as_str()) => Err(format!("<{}> cannot contain children", n.tag)),
        _ => Ok(()),
    }
}

struct Plan {
    acts: Vec<Act>,
    created: Vec<String>,
    id_map: Vec<(String, String)>,
    dropped: Vec<String>,
    warnings: Vec<String>,
}

/// Lays out new trees under `parent` at `orders`, choosing ids.
fn lay_trees(trees: Vec<NodeTree>, parent: &str, root: &str, orders: Vec<String>, sim: &mut Sim, plan: &mut Plan) {
    for (t, o) in trees.into_iter().zip(orders) {
        let mut d = t.data;
        d.parent = Some(parent.to_owned());
        d.root = Some(root.to_owned());
        d.order = o.clone();
        let id = d.id.clone();
        sim.place(&id, SimNode { kind: d.kind, tag: d.tag.clone(), parent: d.parent.clone(), order: o });
        plan.created.push(id.clone());
        plan.acts.push(Act::Create(Box::new(d)));
        let n = t.children.len();
        lay_trees(t.children, &id, root, order::n_between(None, None, n), sim, plan);
    }
}

/// Parses `html` into trees with ids that are free in the sim (`reuse` may be taken again).
fn parse_trees(html_src: &str, sim: &Sim, reuse: &HashSet<String>, plan: &mut Plan) -> Vec<NodeTree> {
    let parsed = sanitize::parse(html_src);
    plan.dropped.extend(parsed.dropped);
    let mut used: HashSet<String> = HashSet::new();
    let mut renamed = Vec::new();
    let page = sim.page;
    let mut ids = |given: Option<&str>| -> String {
        if let Some(g) = given
            && !used.contains(g)
            && (reuse.contains(g) || !sim.exists(g))
        {
            used.insert(g.to_owned());
            return g.to_owned();
        }
        let fresh = loop {
            let id = page.fresh_id();
            if !used.contains(&id) && !sim.exists(&id) {
                break id;
            }
        };
        if let Some(g) = given {
            renamed.push((g.to_owned(), fresh.clone()));
        }
        used.insert(fresh.clone());
        fresh
    };
    let (trees, more) = html::build(&parsed.roots, &mut ids);
    plan.dropped.extend(more);
    if !renamed.is_empty() {
        plan.warnings.push(format!(
            "Gave new ids to {} element(s) whose data-b-id is already in use (see idMap)",
            renamed.len()
        ));
        plan.id_map.extend(renamed);
    }
    trees
}

fn check_style(id: &str, name: &str, value: Option<&str>, plan: &mut Plan) -> Result<(), String> {
    match value {
        None => {
            plan.acts.push(Act::Style { id: id.into(), k: name.trim().to_ascii_lowercase(), v: None });
            Ok(())
        }
        Some(v) => {
            let (k, v) = css::validate(name, v).map_err(|e| e.describe(name, v))?;
            plan.acts.push(Act::Style { id: id.into(), k, v: Some(v) });
            Ok(())
        }
    }
}

fn plan_op(i: usize, op: &Op, frame: &str, sim: &mut Sim, plan: &mut Plan) -> Result<(), OpsError> {
    let e = |m: String| refuse(i, op, m);
    let need = |sim: &Sim, id: &str| -> Result<SimNode, OpsError> {
        let n = sim.get(id).ok_or_else(|| refuse(i, op, sim.page.missing(id)))?;
        if sim.frame_of(id).as_deref() != Some(frame) {
            return Err(refuse(i, op, format!("{id} is not in frame {frame}")));
        }
        Ok(n)
    };
    let not_frame = |n: &SimNode, id: &str| -> Result<(), OpsError> {
        if n.kind == Kind::Frame {
            Err(refuse(i, op, format!("{id} is the frame itself; use update_frame or delete_frames")))
        } else {
            Ok(())
        }
    };
    match op {
        Op::SetStyles { id, styles } => {
            need(sim, id)?;
            if styles.0.is_empty() {
                return Err(e("no styles given".into()));
            }
            for (k, v) in &styles.0 {
                check_style(id, k, v.as_deref(), plan).map_err(|m| e(format!("refused {m}")))?;
            }
        }
        Op::ApplyToken { id, property, token } => {
            need(sim, id)?;
            if !token_ok(token) {
                return Err(e(format!("{token:?} is not a token name")));
            }
            let t = token.strip_prefix("--").unwrap_or(token);
            check_style(id, property, Some(&format!("var(--{t})")), plan).map_err(|m| e(format!("refused {m}")))?;
        }
        Op::SetText { id, text, runs } => {
            let n = need(sim, id)?;
            not_frame(&n, id)?;
            let runs = match (text, runs) {
                (Some(t), None) => text_runs(t),
                (None, Some(r)) => {
                    for run in r {
                        for (k, v) in &run.marks {
                            if !html::MARK_ORDER.contains(&k.as_str()) {
                                return Err(e(format!("unknown mark {k:?}; marks are {}", html::MARK_ORDER.join(", "))));
                            }
                            if k == "span" && !v.is_empty() {
                                let (_, refused) = css::parse_style(v);
                                if !refused.is_empty() {
                                    return Err(e(format!("refused span style: {}", refused.join("; "))));
                                }
                            }
                        }
                    }
                    model::normalize_runs(r.clone())
                }
                _ => return Err(e("give exactly one of text or runs".into())),
            };
            let to_text = match n.kind {
                Kind::Text => false,
                Kind::El if !VOID_TAGS.contains(&n.tag.as_str()) && sim.child_ids(id).is_empty() => true,
                _ => {
                    let sub = sim.subtree(id);
                    let mut text_kids = Vec::new();
                    for cid in sub.into_iter().skip(1) {
                        if let Some(sn) = sim.get(&cid)
                            && sn.kind == Kind::Text
                        {
                            let preview = sim
                                .page
                                .node(&cid)
                                .map(|nd| {
                                    let t = model::runs_text(&nd.text);
                                    let trimmed: String = t.trim().chars().take(32).collect();
                                    if trimmed.is_empty() {
                                        format!("#{cid} ({})", sn.tag)
                                    } else {
                                        format!("#{cid} ({} \"{trimmed}\")", sn.tag)
                                    }
                                })
                                .unwrap_or_else(|| format!("#{cid} ({})", sn.tag));
                            text_kids.push(preview);
                            if text_kids.len() >= 8 {
                                break;
                            }
                        }
                    }
                    let hint = if text_kids.is_empty() {
                        format!("No text layers exist inside {id}; use insert_html or replace_html to add text.")
                    } else {
                        format!("Text layers inside {id}: {}", text_kids.join(", "))
                    };
                    return Err(e(format!("{id} holds child layers, not text; set_text works on text layers. {hint}")));
                }
            };
            if to_text {
                sim.place(id, SimNode { kind: Kind::Text, ..n });
            }
            plan.acts.push(Act::Runs { id: id.clone(), runs, kind: to_text });
        }
        Op::SetAttributes { id, attributes } => {
            let n = need(sim, id)?;
            for (k, v) in &attributes.0 {
                let k = k.trim().to_ascii_lowercase();
                if k == "style" || k == "class" {
                    let hint = if k == "class" {
                        "use set_styles for CSS declarations, or pass Tailwind classes inside write_html / replace_html"
                    } else {
                        "use set_styles for CSS declarations"
                    };
                    return Err(e(format!("{k} is not an attribute canvas layers keep; {hint}")));
                }
                if let Some(v) = v
                    && !sanitize::attr_allowed(&n.tag, &k, v)
                {
                    return Err(e(format!("{k} is not an attribute canvas layers keep (use set_styles for styling or set_role for ARIA roles)")));
                }
                plan.acts.push(Act::Attr { id: id.clone(), k, v: v.clone() });
            }
        }
        Op::InsertHtml { parent, html, position } => {
            let p = need(sim, parent)?;
            holds_children(&p).map_err(|m| e(format!("cannot insert into {parent}: {m}")))?;
            let trees = parse_trees(html, sim, &HashSet::new(), plan);
            if trees.is_empty() {
                return Err(e("nothing to insert after sanitizing".into()));
            }
            let first = sim.order_at(parent, position, None).map_err(e)?;
            // Spread the roots between the chosen slot and the next sibling.
            let next = {
                let list = sim.kids(parent).clone();
                list.iter().map(|(o, _)| o.clone()).find(|o| o.as_str() > first.as_str())
            };
            let mut orders = vec![first.clone()];
            orders.extend(order::n_between(Some(&first), next.as_deref(), trees.len() - 1));
            lay_trees(trees, parent, frame, orders, sim, plan);
        }
        Op::ReplaceHtml { id, html } => {
            let n = need(sim, id)?;
            not_frame(&n, id)?;
            let parent = n.parent.clone().expect("non-frames have parents");
            let old: Vec<String> = sim.subtree(id);
            let reuse: HashSet<String> = old.iter().cloned().collect();
            let mut trees = parse_trees(html, sim, &reuse, plan);
            if trees.is_empty() {
                return Err(e("nothing left after sanitizing; use delete to remove a layer".into()));
            }
            // One root that brought no id keeps the replaced layer's id.
            if trees.len() == 1 && !trees.iter().any(|t| t.data.id == *id) {
                let given_elsewhere = {
                    let mut all = Vec::new();
                    trees[0].ids(&mut all);
                    all.contains(id)
                };
                let incoming_had_id = plan.id_map.iter().any(|(_, new)| *new == trees[0].data.id);
                if !given_elsewhere && !incoming_had_id {
                    trees[0].data.id = id.clone();
                }
            }
            let siblings = sim.kids(&parent).clone();
            let at = siblings.iter().position(|(_, c)| c == id).unwrap_or(siblings.len());
            let prev = at.checked_sub(1).map(|j| siblings[j].0.clone());
            let next = siblings.get(at + 1).map(|(o, _)| o.clone());
            for o in &old {
                plan.acts.push(Act::Delete(o.clone()));
            }
            sim.remove(id);
            let orders = order::n_between(prev.as_deref(), next.as_deref(), trees.len());
            let before = plan.created.len();
            lay_trees(trees, &parent, frame, orders, sim, plan);
            // Ids that survive the replacement are changes, not creations.
            let kept: HashSet<&String> = reuse.iter().collect();
            let mut i2 = before;
            while i2 < plan.created.len() {
                if kept.contains(&plan.created[i2]) {
                    plan.created.remove(i2);
                } else {
                    i2 += 1;
                }
            }
        }
        Op::Move { id, position } => {
            let n = need(sim, id)?;
            not_frame(&n, id)?;
            let parent = n.parent.clone().expect("non-frames have parents");
            let o = sim.order_at(&parent, position, Some(id)).map_err(e)?;
            sim.place(id, SimNode { order: o.clone(), ..n });
            plan.acts.push(Act::Place { id: id.clone(), parent, root: frame.into(), order: o });
        }
        Op::Reparent { id, parent, position } => {
            let n = need(sim, id)?;
            not_frame(&n, id)?;
            let p = need(sim, parent)?;
            holds_children(&p).map_err(|m| e(format!("cannot move into {parent}: {m}")))?;
            if sim.is_ancestor(id, parent) {
                return Err(e(format!("{parent} is inside {id}; a layer cannot hold itself")));
            }
            let o = sim.order_at(parent, position, Some(id)).map_err(e)?;
            sim.place(id, SimNode { parent: Some(parent.clone()), order: o.clone(), ..n });
            plan.acts.push(Act::Place { id: id.clone(), parent: parent.clone(), root: frame.into(), order: o });
        }
        Op::Duplicate { id, position } => {
            let n = need(sim, id)?;
            not_frame(&n, id)?;
            let parent = n.parent.clone().expect("non-frames have parents");
            let pos = position.clone().unwrap_or(Position::After(id.clone()));
            let o = sim.order_at(&parent, &pos, None).map_err(e)?;
            let ids = sim.subtree(id);
            let mut map: HashMap<String, String> = HashMap::new();
            for old in &ids {
                let new = loop {
                    let c = sim.page.fresh_id();
                    if !sim.exists(&c) && !map.values().any(|v| *v == c) {
                        break c;
                    }
                };
                map.insert(old.clone(), new);
            }
            for old in &ids {
                let src = sim.get(old).expect("subtree nodes exist");
                let (par, ord) = if old == id {
                    (parent.clone(), o.clone())
                } else {
                    (map[src.parent.as_ref().expect("child has parent")].clone(), src.order.clone())
                };
                let new = map[old].clone();
                sim.place(&new, SimNode { parent: Some(par.clone()), order: ord.clone(), ..src });
                plan.acts.push(Act::Copy { from: old.clone(), id: new.clone(), parent: par, root: frame.into(), order: ord });
                plan.created.push(new.clone());
                plan.id_map.push((old.clone(), new));
            }
        }
        Op::Delete { ids } => {
            if ids.is_empty() {
                return Err(e("no ids given".into()));
            }
            for id in ids {
                let n = need(sim, id)?;
                not_frame(&n, id)?;
                for d in sim.subtree(id) {
                    plan.acts.push(Act::Delete(d));
                }
                sim.remove(id);
            }
        }
        Op::Rename { id, name } => {
            need(sim, id)?;
            let v = name.as_ref().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
            plan.acts.push(Act::Name { id: id.clone(), v });
        }
        Op::SetRole { id, role } => {
            need(sim, id)?;
            let v = role.as_ref().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
            plan.acts.push(Act::Role { id: id.clone(), v });
        }
        Op::SetFlags { id, hidden, locked } => {
            need(sim, id)?;
            if let Some(h) = hidden {
                plan.acts.push(Act::Flag { id: id.clone(), k: "hidden", v: *h });
            }
            if let Some(l) = locked {
                plan.acts.push(Act::Flag { id: id.clone(), k: "locked", v: *l });
            }
        }
        Op::SetMaterial { ids, material } => {
            for id in ids {
                need(sim, id)?;
                for (k, v) in &material.0 {
                    // Each setting is checked and normalized (D-165); null clears one.
                    let v = match v.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                        Some(v) => Some(crate::material::check(k, v).map_err(e)?),
                        None => {
                            if !crate::material::known(k) {
                                return Err(e(format!("{k:?} is not a material setting")));
                            }
                            None
                        }
                    };
                    plan.acts.push(Act::Mat { id: id.clone(), k: k.clone(), v });
                }
            }
        }
        Op::SetLink { ids, link } => {
            for id in ids {
                need(sim, id)?;
                for (k, v) in &link.0 {
                    let v = v.as_deref().map(str::trim).filter(|v| !v.is_empty());
                    let ok_value = |v: &str| v.len() <= 64 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
                    match (k.as_str(), v) {
                        ("screen" | "theme" | "taste" | "slot", Some(v)) if !ok_value(v) => {
                            return Err(e(format!("{v:?} is not a {k} id")));
                        }
                        ("screen" | "theme" | "taste" | "slot", _) => {}
                        // Who made a frame (D-229): the agent's client name, shown on its label.
                        ("by", Some(v)) if !ok_value(v) => return Err(e(format!("{v:?} is not an agent name (letters, digits, - and _)"))),
                        ("by", _) => {}
                        // Prototyping (D-162): where a click goes, how, and how long it takes.
                        ("go", Some(v)) if v != "back" && !ok_value(v) => return Err(e(format!("{v:?} is not a frame id or \"back\""))),
                        ("go-anim", Some(v)) if !crate::motion::TRANSITIONS.contains(&v) => {
                            return Err(e(format!("go-anim is one of {}", crate::motion::TRANSITIONS.join(", "))));
                        }
                        ("go-ms", Some(v)) if !v.parse::<u32>().is_ok_and(|n| n <= 5000) => return Err(e("go-ms is 0 to 5000".into())),
                        ("go" | "go-anim" | "go-ms", _) => {}
                        // Review (D-162): a frame's approval.
                        ("approval", Some(v)) if !matches!(v, "approved" | "changes" | "review") => {
                            return Err(e("approval is approved, changes or review".into()));
                        }
                        ("approval", _) => {}
                        // States of a screen (D-163): which state a frame's child container is.
                        ("screen-state", Some(v)) if !ok_value(v) => return Err(e(format!("{v:?} is not a state name (letters, digits, - and _)"))),
                        ("screen-state", _) => {}
                        // Versions of one element (D-263): `<group>.<number>`, the same group for all.
                        ("version", Some(v)) if !v.split_once('.').is_some_and(|(g, n)| ok_value(g) && n.parse::<u32>().is_ok()) => return Err(e(format!("{v:?} is not a version (group.number)"))),
                        ("version", _) => {}
                        // Rows filled from data (D-266): which row, what each layer shows, and the source.
                        ("row", Some(v)) if !v.split_once('.').is_some_and(|(g, n)| ok_value(g) && n.parse::<u32>().is_ok()) => return Err(e(format!("{v:?} is not a row (group.number)"))),
                        ("cell" | "rows", Some(v)) if v.len() > 2000 => return Err(e(format!("{k} is too long"))),
                        ("row" | "cell" | "rows", _) => {}
                        // "Show at every screen" (D-162): live mirrors of a frame at each screen width.
                        ("mirrors", Some(v)) if v != "on" => return Err(e("mirrors is on (or empty to turn it off)".into())),
                        ("mirrors", _) => {}
                        // The device drawn around a frame (D-280).
                        ("device", Some(v)) if !matches!(v, "iphone" | "android" | "tablet") => return Err(e("device is iphone, android or tablet (or empty for none)".into())),
                        ("device", _) => {}
                        // Breakpoints (D-162): declarations for frames narrower than the width.
                        (k, v) if k.strip_prefix("bp-").is_some_and(|w| w.parse::<u32>().is_ok_and(|w| (120..=4000).contains(&w))) => {
                            if let Some(v) = v {
                                let decls = crate::motion::declarations(v).map_err(e)?;
                                plan.acts.push(Act::Link { id: id.clone(), k: k.to_owned(), v: Some(decls) });
                                continue;
                            }
                        }
                        _ => return Err(e(format!("{k:?} is not a link (screen, theme, taste, slot, go, go-anim, go-ms, approval, mirrors, screen-state or bp-<width>)"))),
                    }
                    plan.acts.push(Act::Link { id: id.clone(), k: k.clone(), v: v.map(str::to_owned) });
                }
            }
        }
    }
    Ok(())
}

/// Checks and applies a batch. `owner` is the writer's claim identity (user origins ignore claims).
pub fn apply_ops(page: &mut Page, req: &OpsRequest, origin: &str, owner: &str, claims: &dyn Claims) -> Result<OpsResult, OpsError> {
    let frame = req.frame.as_str();
    let whole = |m: String| OpsError { op: -1, kind: "apply_ops".into(), message: m };
    if page.kind(frame) != Some(Kind::Frame) {
        return Err(whole(format!("no frame {frame}")));
    }
    if req.ops.is_empty() {
        return Err(whole("no ops given".into()));
    }
    // Stale revision: commutative ops on untouched nodes still land; anything else conflicts.
    let current = page.rev(frame);
    if let Some(rev) = req.rev
        && rev < current
    {
        let mut conflicts = Vec::new();
        for (i, op) in req.ops.iter().enumerate() {
            if !op.commutative() {
                conflicts.push(Conflict {
                    op: i as u32,
                    id: op.targets().first().map(|s| (*s).to_owned()).unwrap_or_default(),
                    reason: format!("the frame changed since rev {rev} (now {current}); re-read and retry"),
                });
                continue;
            }
            for t in op.targets() {
                if page.node_rev(t) > rev {
                    conflicts.push(Conflict {
                        op: i as u32,
                        id: t.to_owned(),
                        reason: format!("{t} changed since rev {rev}"),
                    });
                }
            }
        }
        if !conflicts.is_empty() {
            return Ok(OpsResult {
                applied: false,
                rev: current,
                conflicts,
                fresh: page.tree_summary(frame, 3, 200),
                ..OpsResult::default()
            });
        }
    }
    // Claims: a subtree claimed by someone else is refused (users always win).
    if !origin.starts_with("user:") {
        for (i, op) in req.ops.iter().enumerate() {
            for t in op.targets() {
                let mut cur = Some(t.to_owned());
                while let Some(c) = cur {
                    if let Some(o) = claims.owner(&c)
                        && o != owner
                    {
                        return Err(refuse(i, op, format!("{t} is claimed by {o}; wait or ask the user")));
                    }
                    cur = page.parent(&c).flatten();
                }
            }
        }
    }
    let mut plan = Plan { acts: Vec::new(), created: Vec::new(), id_map: Vec::new(), dropped: Vec::new(), warnings: Vec::new() };
    {
        let mut sim = Sim::new(page);
        for (i, op) in req.ops.iter().enumerate() {
            plan_op(i, op, frame, &mut sim, &mut plan)?;
        }
    }
    let ((), ch) = page.write(origin, |txn, nodes| run_acts(txn, nodes, &plan.acts));
    let created: HashSet<&String> = plan.created.iter().collect();
    let mut changed: Vec<String> = ch.put.iter().filter(|id| !created.contains(id)).cloned().collect();
    changed.sort();
    let mut deleted = ch.del.clone();
    deleted.sort();
    plan.dropped.dedup();
    Ok(OpsResult {
        applied: true,
        rev: page.rev(frame),
        changed,
        created: plan.created,
        deleted,
        id_map: plan.id_map,
        dropped: plan.dropped,
        warnings: plan.warnings,
        conflicts: Vec::new(),
        fresh: Vec::new(),
        replayed: false,
    })
}

/// A top-level text run (`#text`) is never addressed by tools as an element; exposed for views.
pub fn is_text_run(n: &NodeData) -> bool {
    n.tag == TEXT_RUN_TAG
}
