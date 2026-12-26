// SPDX-License-Identifier: AGPL-3.0-only
//! The page document model in yrs (ARCHITECTURE §2.2, D-003): a flat map of nodes keyed by their
//! eight-character id, each a YMap holding `parent` + fractional `order`, attributes and styles
//! as nested maps, and inline rich text as a YText.

use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;
use yrs::types::text::YChange;
use yrs::{Any, In, Map, MapPrelim, MapRef, Out, ReadTxn, Text, TextPrelim, TextRef, TransactionMut};

pub const NODES: &str = "nodes";
pub const META: &str = "meta";

/// Field names inside a node map.
pub mod f {
    pub const KIND: &str = "kind";
    pub const TAG: &str = "tag";
    pub const PARENT: &str = "parent";
    pub const ROOT: &str = "root";
    pub const ORDER: &str = "order";
    pub const NAME: &str = "name";
    pub const ROLE: &str = "role";
    pub const ATTRS: &str = "attrs";
    pub const STYLE: &str = "style";
    pub const TEXT: &str = "text";
    pub const SVG: &str = "svg";
    pub const FLAGS: &str = "flags";
    pub const FRAME: &str = "frame";
    pub const MAT: &str = "mat";
    pub const LINK: &str = "link";
}

/// The tag of an anonymous text run between blocks: serialized as bare text.
pub const TEXT_RUN_TAG: &str = "#text";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Frame,
    El,
    Text,
    Svg,
    Instance,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Frame => "frame",
            Kind::El => "el",
            Kind::Text => "text",
            Kind::Svg => "svg",
            Kind::Instance => "instance",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "frame" => Kind::Frame,
            "el" => Kind::El,
            "text" => Kind::Text,
            "svg" => Kind::Svg,
            "instance" => Kind::Instance,
            _ => return None,
        })
    }
}

/// A uniformly formatted piece of inline text. `br` runs are line breaks (an embed in the YText).
/// Marks are inline tags (`strong`, `em`, `a`, `code`…) → value; `span` carries its style.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
pub struct Run {
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub br: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub marks: BTreeMap<String, String>,
}

impl Run {
    pub fn plain(text: impl Into<String>) -> Run {
        Run { text: text.into(), ..Run::default() }
    }
}

/// Plain text of runs (`br` → newline).
pub fn runs_text(runs: &[Run]) -> String {
    runs.iter().map(|r| if r.br { "\n" } else { r.text.as_str() }).collect()
}

/// Merges adjacent runs with the same marks and drops empty ones.
pub fn normalize_runs(runs: Vec<Run>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for r in runs {
        if !r.br && r.text.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut()
            && !last.br
            && !r.br
            && last.marks == r.marks
        {
            last.text.push_str(&r.text);
            continue;
        }
        out.push(r);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type, Default)]
pub struct FrameBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Everything a node holds, read out of the document. Attributes and material are sorted by
/// name; styles keep the order they were written in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NodeData {
    pub id: String,
    pub kind: Kind,
    pub tag: String,
    pub parent: Option<String>,
    /// The frame this node belongs to (itself for a frame). Kept for orphan repair.
    pub root: Option<String>,
    pub order: String,
    pub name: Option<String>,
    pub role: Option<String>,
    pub attrs: Vec<(String, String)>,
    pub style: Vec<(String, String)>,
    pub text: Vec<Run>,
    pub svg: Option<String>,
    pub hidden: bool,
    pub locked: bool,
    pub frame: Option<FrameBox>,
    pub mat: Vec<(String, String)>,
    /// Design-system links, sorted by name (D-156): on a frame `screen`, `theme`, `taste`; on a
    /// main component's root `component`; on an instance's root `instance` and `overrides`; on
    /// a node inside an instance `src` (the main's node it mirrors); on a slot `slot`.
    #[serde(default)]
    pub link: Vec<(String, String)>,
}

impl NodeData {
    pub fn new(id: impl Into<String>, kind: Kind, tag: impl Into<String>) -> NodeData {
        NodeData {
            id: id.into(),
            kind,
            tag: tag.into(),
            parent: None,
            root: None,
            order: String::new(),
            name: None,
            role: None,
            attrs: Vec::new(),
            style: Vec::new(),
            text: Vec::new(),
            svg: None,
            hidden: false,
            locked: false,
            frame: None,
            mat: Vec::new(),
            link: Vec::new(),
        }
    }
}

// ---------- reading ----------

pub fn str_of(v: Option<Out>) -> Option<String> {
    match v {
        Some(Out::Any(Any::String(s))) => Some(s.to_string()),
        _ => None,
    }
}

fn num_of(v: Option<Out>) -> Option<f64> {
    match v {
        Some(Out::Any(Any::Number(n))) => n.as_f64(),
        _ => None,
    }
}

fn bool_of(v: Option<Out>) -> bool {
    matches!(v, Some(Out::Any(Any::Bool(true))))
}

fn sub_map<T: ReadTxn>(txn: &T, node: &MapRef, key: &str) -> Option<MapRef> {
    match node.get(txn, key) {
        Some(Out::YMap(m)) => Some(m),
        _ => None,
    }
}

pub fn node_map<T: ReadTxn>(txn: &T, nodes: &MapRef, id: &str) -> Option<MapRef> {
    match nodes.get(txn, id) {
        Some(Out::YMap(m)) => Some(m),
        _ => None,
    }
}

fn sorted_strings<T: ReadTxn>(txn: &T, m: Option<MapRef>) -> Vec<(String, String)> {
    let Some(m) = m else { return Vec::new() };
    let mut v: Vec<(String, String)> = m
        .iter(txn)
        .filter_map(|(k, v)| str_of(Some(v)).map(|v| (k.to_owned(), v)))
        .collect();
    v.sort();
    v
}

/// Style entries are `[order, value]` arrays so declaration order survives map iteration.
fn style_entries<T: ReadTxn>(txn: &T, m: &MapRef) -> Vec<(f64, String, String)> {
    let mut v: Vec<(f64, String, String)> = m
        .iter(txn)
        .filter_map(|(k, v)| match v {
            Out::Any(Any::Array(a)) => match (a.first(), a.get(1)) {
                (Some(Any::Number(o)), Some(Any::String(s))) => Some((o.as_f64()?, k.to_owned(), s.to_string())),
                _ => None,
            },
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    v
}

pub fn read_style<T: ReadTxn>(txn: &T, node: &MapRef) -> Vec<(String, String)> {
    match sub_map(txn, node, f::STYLE) {
        Some(m) => style_entries(txn, &m).into_iter().map(|(_, k, v)| (k, v)).collect(),
        None => Vec::new(),
    }
}

pub fn text_ref<T: ReadTxn>(txn: &T, node: &MapRef) -> Option<TextRef> {
    match node.get(txn, f::TEXT) {
        Some(Out::YText(t)) => Some(t),
        _ => None,
    }
}

pub fn read_runs<T: ReadTxn>(txn: &T, text: &TextRef) -> Vec<Run> {
    let mut runs = Vec::new();
    for d in text.diff(txn, YChange::identity) {
        let marks: BTreeMap<String, String> = d
            .attributes
            .map(|a| {
                a.iter()
                    .filter_map(|(k, v)| match v {
                        Any::String(s) => Some((k.to_string(), s.to_string())),
                        Any::Bool(true) => Some((k.to_string(), String::new())),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        match d.insert {
            Out::Any(Any::String(s)) => runs.push(Run { text: s.to_string(), br: false, marks }),
            Out::Any(Any::Map(m)) if m.contains_key("br") => runs.push(Run { text: String::new(), br: true, marks }),
            _ => {}
        }
    }
    normalize_runs(runs)
}

pub fn read_node_map<T: ReadTxn>(txn: &T, id: &str, m: &MapRef) -> Option<NodeData> {
    let mut kind = None;
    let mut tag = String::new();
    let mut parent = None;
    let mut root = None;
    let mut order = String::new();
    let mut name = None;
    let mut role = None;
    let mut attrs = Vec::new();
    let mut style = Vec::new();
    let mut text = Vec::new();
    let mut svg = None;
    let mut hidden = false;
    let mut locked = false;
    let mut frame = None;
    let mut mat = Vec::new();
    let mut link = Vec::new();
    for (fk, fv) in m.iter(txn) {
        match fk {
            f::KIND => kind = str_of(Some(fv)).and_then(|s| Kind::parse(&s)),
            f::TAG => tag = str_of(Some(fv)).unwrap_or_default(),
            f::PARENT => parent = str_of(Some(fv)),
            f::ROOT => root = str_of(Some(fv)),
            f::ORDER => order = str_of(Some(fv)).unwrap_or_default(),
            f::NAME => name = str_of(Some(fv)),
            f::ROLE => role = str_of(Some(fv)),
            f::SVG => svg = str_of(Some(fv)),
            f::ATTRS => {
                if let Out::YMap(sm) = fv {
                    attrs = sorted_strings(txn, Some(sm));
                }
            }
            f::MAT => {
                if let Out::YMap(sm) = fv {
                    mat = sorted_strings(txn, Some(sm));
                }
            }
            f::LINK => {
                if let Out::YMap(sm) = fv {
                    link = sorted_strings(txn, Some(sm));
                }
            }
            f::STYLE => {
                if let Out::YMap(sm) = fv {
                    style = style_entries(txn, &sm).into_iter().map(|(_, k, v)| (k, v)).collect();
                }
            }
            f::TEXT => {
                if let Out::YText(t) = fv {
                    text = read_runs(txn, &t);
                }
            }
            f::FLAGS => {
                if let Out::YMap(fl) = fv {
                    for (flk, flv) in fl.iter(txn) {
                        if bool_of(Some(flv)) {
                            if flk == "hidden" {
                                hidden = true;
                            } else if flk == "locked" {
                                locked = true;
                            }
                        }
                    }
                }
            }
            f::FRAME => {
                if let Out::YMap(fm) = fv {
                    let mut fb = FrameBox::default();
                    for (fmk, fmv) in fm.iter(txn) {
                        if let Some(val) = num_of(Some(fmv)) {
                            match fmk {
                                "x" => fb.x = val,
                                "y" => fb.y = val,
                                "w" => fb.w = val,
                                "h" => fb.h = val,
                                _ => {}
                            }
                        }
                    }
                    frame = Some(fb);
                }
            }
            _ => {}
        }
    }
    Some(NodeData {
        id: id.to_owned(),
        kind: kind?,
        tag,
        parent,
        root,
        order,
        name,
        role,
        attrs,
        style,
        text,
        svg,
        hidden,
        locked,
        frame,
        mat,
        link,
    })
}

pub fn read_node<T: ReadTxn>(txn: &T, nodes: &MapRef, id: &str) -> Option<NodeData> {
    let m = node_map(txn, nodes, id)?;
    read_node_map(txn, id, &m)
}

/// Reads every valid node in one pass over `nodes`, sorted by id.
pub fn read_all_nodes<T: ReadTxn>(txn: &T, nodes: &MapRef) -> Vec<NodeData> {
    let mut out = Vec::with_capacity(nodes.len(txn) as usize);
    for (id, v) in nodes.iter(txn) {
        if let Out::YMap(m) = v
            && let Some(n) = read_node_map(txn, id, &m)
        {
            out.push(n);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Structural fields only: cheap, for the index.
pub fn read_struct_map<T: ReadTxn>(txn: &T, m: &MapRef) -> Option<(Kind, String, Option<String>, String)> {
    let kind = Kind::parse(&str_of(m.get(txn, f::KIND))?)?;
    Some((
        kind,
        str_of(m.get(txn, f::TAG)).unwrap_or_default(),
        str_of(m.get(txn, f::PARENT)),
        str_of(m.get(txn, f::ORDER)).unwrap_or_default(),
    ))
}

pub fn read_struct<T: ReadTxn>(txn: &T, nodes: &MapRef, id: &str) -> Option<(Kind, String, Option<String>, String)> {
    let m = node_map(txn, nodes, id)?;
    read_struct_map(txn, &m)
}

// ---------- writing ----------

fn opt_str(m: &MapRef, txn: &mut TransactionMut, key: &str, v: Option<&str>) {
    match v {
        Some(v) => {
            m.insert(txn, key, v);
        }
        None => {
            m.remove(txn, key);
        }
    }
}

fn mark_attrs(marks: &BTreeMap<String, String>) -> yrs::types::Attrs {
    marks.iter().map(|(k, v)| (k.as_str().into(), Any::from(v.as_str()))).collect()
}

/// Appends runs at the end of `text` (UTF-16 offsets).
pub fn insert_runs(txn: &mut TransactionMut, text: &TextRef, at: u32, runs: &[Run]) {
    let mut idx = at;
    for r in runs {
        if r.br {
            let br = Any::from(std::collections::HashMap::from([("br".to_owned(), Any::Bool(true))]));
            if r.marks.is_empty() {
                text.insert_embed(txn, idx, br);
            } else {
                text.insert_embed_with_attributes(txn, idx, br, mark_attrs(&r.marks));
            }
            idx += 1;
        } else if !r.text.is_empty() {
            // Explicit (possibly empty) attributes so a run never inherits its neighbour's marks.
            let mut attrs = mark_attrs(&r.marks);
            for k in crate::html::MARK_ORDER {
                attrs.entry((*k).into()).or_insert(Any::Null);
            }
            text.insert_with_attributes(txn, idx, &r.text, attrs);
            idx += r.text.encode_utf16().count() as u32;
        }
    }
}

/// Replaces the runs of a text node. A person's plain-text edit of a plain run touches only the
/// changed middle, so concurrent typing elsewhere in the run merges character by character.
pub fn set_runs(txn: &mut TransactionMut, node: &MapRef, runs: &[Run]) {
    let text = match text_ref(txn, node) {
        Some(t) => t,
        None => node.insert(txn, f::TEXT, TextPrelim::new("")),
    };
    let old = read_runs(txn, &text);
    if old == runs {
        return;
    }
    let plain = |rs: &[Run]| rs.len() <= 1 && rs.iter().all(|r| !r.br && r.marks.is_empty());
    // Only a person's edit is diffed: splitting items and later deleting their node is a case yrs's
    // undo cannot always restore (a split piece is lost), so agents and the system replace the
    // whole text, which undoes exactly (props::undo_after_do_is_identity).
    let human = txn.origin().is_some_and(|o| o.as_ref().starts_with(b"user:"));
    if human && plain(&old) && plain(runs) && !old.is_empty() && !runs.is_empty() {
        let a: Vec<u16> = old[0].text.encode_utf16().collect();
        let b: Vec<u16> = runs[0].text.encode_utf16().collect();
        let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
        let del = (a.len() - pre - suf) as u32;
        if del > 0 {
            text.remove_range(txn, pre as u32, del);
        }
        let ins = String::from_utf16_lossy(&b[pre..b.len() - suf]);
        if !ins.is_empty() {
            text.insert(txn, pre as u32, &ins);
        }
        return;
    }
    let len = text.len(txn);
    if len > 0 {
        text.remove_range(txn, 0, len);
    }
    insert_runs(txn, &text, 0, runs);
}

fn string_map(entries: &[(String, String)]) -> MapPrelim {
    entries.iter().map(|(k, v)| (k.as_str(), In::from(v.as_str()))).collect()
}

/// Creates (or overwrites) a node with all of its content.
pub fn write_node(txn: &mut TransactionMut, nodes: &MapRef, n: &NodeData) {
    let mut fields: Vec<(&str, In)> = vec![
        (f::KIND, In::from(n.kind.as_str())),
        (f::TAG, In::from(n.tag.as_str())),
        (f::ORDER, In::from(n.order.as_str())),
        (f::ATTRS, In::Map(string_map(&n.attrs))),
        (
            f::STYLE,
            In::Map(
                n.style
                    .iter()
                    .enumerate()
                    .map(|(i, (k, v))| (k.as_str(), In::Any(style_cell(i as f64, v))))
                    .collect(),
            ),
        ),
        (
            f::FLAGS,
            In::Map(MapPrelim::from([("hidden", In::from(n.hidden)), ("locked", In::from(n.locked))])),
        ),
    ];
    if let Some(p) = &n.parent {
        fields.push((f::PARENT, In::from(p.as_str())));
    }
    if let Some(r) = &n.root {
        fields.push((f::ROOT, In::from(r.as_str())));
    }
    if let Some(v) = &n.name {
        fields.push((f::NAME, In::from(v.as_str())));
    }
    if let Some(v) = &n.role {
        fields.push((f::ROLE, In::from(v.as_str())));
    }
    if let Some(v) = &n.svg {
        fields.push((f::SVG, In::from(v.as_str())));
    }
    if let Some(b) = n.frame {
        fields.push((f::FRAME, In::Map(frame_prelim(b))));
    }
    if !n.mat.is_empty() {
        fields.push((f::MAT, In::Map(string_map(&n.mat))));
    }
    if !n.link.is_empty() {
        fields.push((f::LINK, In::Map(string_map(&n.link))));
    }
    let m = nodes.insert(txn, n.id.as_str(), MapPrelim::from_iter(fields));
    if n.kind == Kind::Text {
        let t = m.insert(txn, f::TEXT, TextPrelim::new(""));
        insert_runs(txn, &t, 0, &n.text);
    }
}

fn frame_prelim(b: FrameBox) -> MapPrelim {
    MapPrelim::from([("x", In::from(b.x)), ("y", In::from(b.y)), ("w", In::from(b.w)), ("h", In::from(b.h))])
}

fn style_cell(order: f64, value: &str) -> Any {
    Any::Array(vec![Any::from(order), Any::from(value)].into())
}

/// Field writers below each write only when the value changes, so no-op edits create no updates.
pub fn set_str(txn: &mut TransactionMut, m: &MapRef, key: &str, v: Option<&str>) {
    if str_of(m.get(txn, key)).as_deref() != v {
        opt_str(m, txn, key, v);
    }
}

fn ensure_sub(txn: &mut TransactionMut, m: &MapRef, key: &str) -> MapRef {
    match sub_map(txn, m, key) {
        Some(s) => s,
        None => m.insert(txn, key, MapPrelim::default()),
    }
}

pub fn set_style(txn: &mut TransactionMut, m: &MapRef, name: &str, value: Option<&str>) {
    let style = ensure_sub(txn, m, f::STYLE);
    let entries = style_entries(txn, &style);
    let current = entries.iter().find(|(_, k, _)| k == name);
    match (current, value) {
        (Some((_, _, v)), Some(nv)) if v == nv => {}
        (Some((o, _, _)), Some(nv)) => {
            style.insert(txn, name, style_cell(*o, nv));
        }
        (None, Some(nv)) => {
            let next = entries.iter().map(|e| e.0).fold(-1.0, f64::max) + 1.0;
            style.insert(txn, name, style_cell(next, nv));
        }
        (Some(_), None) => {
            style.remove(txn, name);
        }
        (None, None) => {}
    }
}

pub fn set_attr(txn: &mut TransactionMut, m: &MapRef, name: &str, value: Option<&str>) {
    let attrs = ensure_sub(txn, m, f::ATTRS);
    set_str(txn, &attrs, name, value);
}

pub fn set_mat(txn: &mut TransactionMut, m: &MapRef, name: &str, value: Option<&str>) {
    let mat = ensure_sub(txn, m, f::MAT);
    set_str(txn, &mat, name, value);
}

pub fn set_link(txn: &mut TransactionMut, m: &MapRef, name: &str, value: Option<&str>) {
    let link = ensure_sub(txn, m, f::LINK);
    set_str(txn, &link, name, value);
}

pub fn set_flag(txn: &mut TransactionMut, m: &MapRef, name: &str, value: bool) {
    let flags = ensure_sub(txn, m, f::FLAGS);
    if bool_of(flags.get(txn, name)) != value {
        flags.insert(txn, name, value);
    }
}

pub fn set_frame_box(txn: &mut TransactionMut, m: &MapRef, b: FrameBox) {
    let fm = ensure_sub(txn, m, f::FRAME);
    for (k, v) in [("x", b.x), ("y", b.y), ("w", b.w), ("h", b.h)] {
        if num_of(fm.get(txn, k)) != Some(v) {
            fm.insert(txn, k, v);
        }
    }
}

/// Brings a node's content in line with `n`, field by field (restore, revert, repair).
pub fn overwrite_node(txn: &mut TransactionMut, nodes: &MapRef, n: &NodeData) {
    let Some(m) = node_map(txn, nodes, &n.id) else {
        write_node(txn, nodes, n);
        return;
    };
    let Some(cur) = read_node(txn, nodes, &n.id) else {
        write_node(txn, nodes, n);
        return;
    };
    if cur.kind != n.kind {
        set_str(txn, &m, f::KIND, Some(n.kind.as_str()));
    }
    set_str(txn, &m, f::TAG, Some(&n.tag));
    set_str(txn, &m, f::PARENT, n.parent.as_deref());
    set_str(txn, &m, f::ROOT, n.root.as_deref());
    set_str(txn, &m, f::ORDER, Some(&n.order));
    set_str(txn, &m, f::NAME, n.name.as_deref());
    set_str(txn, &m, f::ROLE, n.role.as_deref());
    set_str(txn, &m, f::SVG, n.svg.as_deref());
    for (k, _) in &cur.attrs {
        if !n.attrs.iter().any(|(nk, _)| nk == k) {
            set_attr(txn, &m, k, None);
        }
    }
    for (k, v) in &n.attrs {
        set_attr(txn, &m, k, Some(v));
    }
    if cur.style != n.style {
        // Rewrite the whole style map so the restored order is exact.
        m.insert(
            txn,
            f::STYLE,
            MapPrelim::from_iter(
                n.style.iter().enumerate().map(|(i, (k, v))| (k.as_str(), In::Any(style_cell(i as f64, v)))),
            ),
        );
    }
    if n.kind == Kind::Text || !cur.text.is_empty() {
        set_runs(txn, &m, &n.text);
    }
    set_flag(txn, &m, "hidden", n.hidden);
    set_flag(txn, &m, "locked", n.locked);
    match n.frame {
        Some(b) => set_frame_box(txn, &m, b),
        None => {
            if cur.frame.is_some() {
                m.remove(txn, f::FRAME);
            }
        }
    }
    for (k, _) in &cur.mat {
        if !n.mat.iter().any(|(nk, _)| nk == k) {
            set_mat(txn, &m, k, None);
        }
    }
    for (k, v) in &n.mat {
        set_mat(txn, &m, k, Some(v));
    }
    for (k, _) in &cur.link {
        if !n.link.iter().any(|(nk, _)| nk == k) {
            set_link(txn, &m, k, None);
        }
    }
    for (k, v) in &n.link {
        set_link(txn, &m, k, Some(v));
    }
}
