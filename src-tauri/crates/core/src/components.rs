// SPDX-License-Identifier: AGPL-3.0-only
//! Components (BUILD §11 Components, step 10; D-158): a main component is a layer marked
//! `component=<id>`; an instance is a materialized copy whose root says `instance=<id>` and whose
//! nodes say `src=<main node>`. Editing the main re-syncs every instance; fields an instance
//! changed itself are listed in its `ov` link and kept. Variants and properties are deltas over
//! the main, states are CSS the frames get, and behaviours make an instance a working control.
//!
//! This module is pure: the project reads the trees, calls `resolve` and `reconcile`, and writes.

use crate::css;
use crate::model::{NodeData, Run};
use crate::ops::text_runs;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum PropKind {
    /// One of `options`; variants say what each value changes.
    Variant,
    /// `true` / `false`: `false` hides the targets.
    Boolean,
    /// Replaces the targets' text.
    Text,
    /// A component id: the target (a nested instance in the main) becomes that component.
    Swap,
    /// A slider (D-257). `options` are its min, max, step and unit; the layers read it as a CSS
    /// variable named after the property (`Dot size` is `var(--dot-size)`).
    Number,
    /// A colour, read the same way.
    Color,
}

impl PropKind {
    /// Set as a CSS variable on the instance's root rather than on target layers.
    pub fn is_dial(self) -> bool {
        matches!(self, PropKind::Number | PropKind::Color)
    }
}

impl PropDef {
    /// The CSS variable a number or colour property sets.
    pub fn css_var(&self) -> String {
        let mut out = String::from("--");
        for c in self.name.trim().chars() {
            if c.is_ascii_alphanumeric() {
                out.push(c.to_ascii_lowercase());
            } else if !out.ends_with('-') {
                out.push('-');
            }
        }
        if out.len() > 2 { out.trim_end_matches('-').to_owned() } else { out }
    }

    /// A slider's min, max, step and unit.
    pub fn range(&self) -> (f64, f64, f64, &str) {
        let n = |i: usize, or: f64| self.options.get(i).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(or);
        (n(0, 0.0), n(1, 100.0), n(2, 1.0), self.options.get(3).map_or("", |u| u.trim()))
    }

    /// Checks a number or colour value and writes it the way it is kept.
    pub fn dial_value(&self, v: &str) -> Result<String, String> {
        if self.kind == PropKind::Color {
            return css::validate("color", v).map(|(_, v)| v).map_err(|e| format!("{}: {}", self.name, e.describe("color", v)));
        }
        let (min, max, _, unit) = self.range();
        let n: f64 = v.trim().trim_end_matches(unit).trim().parse().ok().filter(|n: &f64| n.is_finite()).ok_or_else(|| format!("{} is a number from {min} to {max}", self.name))?;
        Ok(n.clamp(min, max).to_string())
    }

    /// What the CSS variable is set to.
    pub fn css_value(&self, v: &str) -> String {
        if self.kind == PropKind::Number { format!("{v}{}", self.range().3) } else { v.to_owned() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PropDef {
    pub name: String,
    pub kind: PropKind,
    #[serde(default)]
    pub default: String,
    /// A variant property's values, or a number's min, max, step and unit.
    #[serde(default)]
    pub options: Vec<String>,
    /// The main's layers it acts on (boolean, text, swap).
    #[serde(default)]
    pub targets: Vec<String>,
}

/// A change to one layer of the main: styles (an empty value removes one), text, visibility.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct Delta {
    pub node: String,
    #[serde(default)]
    pub styles: Vec<(String, String)>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub hidden: Option<bool>,
}

/// What a combination of variant values changes (`when` lists property = value).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub when: Vec<(String, String)>,
    #[serde(default)]
    pub deltas: Vec<Delta>,
}

/// An interaction state's styles (hover, focus, pressed, disabled…), as CSS every frame gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StateDef {
    pub state: String,
    #[serde(default)]
    pub deltas: Vec<Delta>,
}

/// The states a component can describe. The first three follow the pointer and keyboard; the
/// rest are chosen on the instance (or set by its behaviour, like `checked`).
pub const STATES: &[&str] = &["hover", "focus", "pressed", "disabled", "loading", "empty", "error", "checked", "selected", "open"];

/// A working control (OpenPencil): what the instance does when tried live or exported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Behaviour {
    Button,
    Switch,
    Checkbox,
    Slider,
    Tabs,
    Textfield,
    Select,
    Dialog,
}

impl Behaviour {
    pub fn as_str(self) -> &'static str {
        match self {
            Behaviour::Button => "button",
            Behaviour::Switch => "switch",
            Behaviour::Checkbox => "checkbox",
            Behaviour::Slider => "slider",
            Behaviour::Tabs => "tabs",
            Behaviour::Textfield => "textfield",
            Behaviour::Select => "select",
            Behaviour::Dialog => "dialog",
        }
    }

    /// The ARIA role an instance with this behaviour gets.
    pub fn role(name: &str) -> Option<&'static str> {
        Some(match name {
            "button" => "button",
            "switch" => "switch",
            "checkbox" => "checkbox",
            "slider" => "slider",
            "tabs" => "tablist",
            "textfield" => "textbox",
            "select" => "combobox",
            "dialog" => "dialog",
            _ => return None,
        })
    }
}

/// A component backed by the linked repo's code (rendered live from step 12; D-158).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CodeRef {
    /// The file in the repo, e.g. `src/components/Button.tsx`.
    pub path: String,
    /// The export, e.g. `Button`.
    pub export: String,
    #[serde(default)]
    pub props: Vec<String>,
}

/// Where a component subscribed from another project's library came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryRef {
    pub library: String,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    pub id: String,
    pub name: String,
    /// The page and layer of the main component.
    pub page: String,
    pub main: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub props: Vec<PropDef>,
    #[serde(default)]
    pub variants: Vec<Variant>,
    #[serde(default)]
    pub states: Vec<StateDef>,
    #[serde(default)]
    pub behaviour: Option<Behaviour>,
    #[serde(default)]
    pub code: Option<CodeRef>,
    #[serde(default)]
    pub library: Option<LibraryRef>,
    #[serde(default)]
    #[specta(type = f64)]
    pub updated: i64,
    #[serde(default)]
    pub by: Option<String>,
}

// ---------- libraries ----------

/// One component as a library carries it: its definition and its main's layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryComponent {
    pub component: Component,
    pub nodes: Vec<NodeData>,
}

/// `library.json`: what a project publishes for other projects (D-158).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFile {
    /// Always `beryl-library`.
    pub kind: String,
    /// The publishing project's id.
    pub id: String,
    pub name: String,
    pub version: u32,
    #[serde(default)]
    pub tokens: Vec<crate::design::Token>,
    #[serde(default)]
    pub components: Vec<LibraryComponent>,
}

pub const LIBRARY_KIND: &str = "beryl-library";

/// A library this project subscribes to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub id: String,
    pub name: String,
    /// Where its `library.json` is.
    pub path: String,
    /// The version accepted here.
    pub version: u32,
    /// The page its main components live on in this project.
    pub page: String,
    /// Each component's fingerprint at that version.
    #[serde(default)]
    pub hashes: Vec<(String, String)>,
}

/// What accepting a library's newer version would change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryUpdate {
    pub library: String,
    pub name: String,
    pub from: u32,
    pub to: u32,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    /// Tokens the update adds or changes.
    pub tokens: Vec<String>,
}

/// A component's fingerprint in a library: its definition and layers, without where they sit.
pub fn fingerprint(lc: &LibraryComponent) -> String {
    let mut c = lc.component.clone();
    c.page = String::new();
    c.library = None;
    c.updated = 0;
    c.by = None;
    let mut nodes = lc.nodes.clone();
    for n in &mut nodes {
        n.root = None;
    }
    if let Some(r) = nodes.first_mut() {
        r.parent = None;
        r.order = String::new();
    }
    let json = serde_json::to_string(&(c, nodes)).unwrap_or_default();
    format!("{:x}", crate::memory::fnv(&json))
}

// ---------- links ----------

pub mod l {
    pub const COMPONENT: &str = "component";
    pub const INSTANCE: &str = "instance";
    pub const SRC: &str = "src";
    pub const OV: &str = "ov";
    pub const SLOT: &str = "slot";
    pub const STATE: &str = "state";
    pub const BEHAVIOUR: &str = "behaviour";
    pub const PROP: &str = "prop:";
}

pub fn link<'a>(n: &'a NodeData, k: &str) -> Option<&'a str> {
    n.link.iter().find(|(name, _)| name == k).map(|(_, v)| v.as_str())
}

pub fn set_link(n: &mut NodeData, k: &str, v: Option<&str>) {
    n.link.retain(|(name, _)| name != k);
    if let Some(v) = v {
        n.link.push((k.to_owned(), v.to_owned()));
        n.link.sort();
    }
}

/// The property values an instance chose (`prop:<name>` links).
pub fn instance_values(root: &NodeData) -> Vec<(String, String)> {
    root.link
        .iter()
        .filter_map(|(k, v)| k.strip_prefix(l::PROP).map(|p| (p.to_owned(), v.clone())))
        .collect()
}

/// The fields an instance node overrides (`text`, `name`, `hidden`, `mat`, `style:<k>`, `attr:<k>`).
pub fn overrides(n: &NodeData) -> Vec<String> {
    link(n, l::OV).map(|v| v.split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect()).unwrap_or_default()
}

pub fn add_overrides(n: &NodeData, fields: &[String]) -> Option<String> {
    let mut cur = overrides(n);
    let before = cur.len();
    for f in fields {
        if !cur.contains(f) {
            cur.push(f.clone());
        }
    }
    (cur.len() != before).then(|| {
        cur.sort();
        cur.join(",")
    })
}

/// Styles an instance root keeps as its own: where it sits, never the main's.
pub const PLACEMENT: &[&str] = &[
    "position", "left", "top", "right", "bottom", "inset", "margin", "margin-top", "margin-right", "margin-bottom",
    "margin-left", "grid-area", "grid-column", "grid-row", "order", "flex", "flex-grow", "flex-shrink", "flex-basis",
    "align-self", "justify-self", "z-index", "translate", "rotate",
];

/// Absolute offsets a new instance never copies from its main.
const OFFSETS: &[&str] = &["left", "top", "right", "bottom", "inset", "z-index"];

// ---------- validation ----------

fn name_ok(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 40
        && s.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
}

fn check_deltas(deltas: &[Delta], main: &HashSet<&str>, what: &str) -> Result<(), String> {
    for d in deltas {
        if !main.contains(d.node.as_str()) {
            return Err(format!("{what}: {} is not a layer of the main component", d.node));
        }
        for (k, v) in &d.styles {
            if !v.is_empty() {
                css::validate(k, v).map_err(|e| format!("{what}: {}", e.describe(k, v)))?;
            }
        }
    }
    Ok(())
}

/// A named slot inside a main component where instances can supply their own content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SlotInfo {
    pub id: String,
    pub name: String,
    pub tag: String,
}

/// Lists every layer marked with a `slot` link inside a component's subtree.
pub fn slots_in(nodes: &[NodeData]) -> Vec<SlotInfo> {
    nodes
        .iter()
        .filter_map(|n| {
            let name = link(n, l::SLOT)?.trim();
            if name.is_empty() {
                return None;
            }
            Some(SlotInfo {
                id: n.id.clone(),
                name: name.to_owned(),
                tag: n.tag.clone(),
            })
        })
        .collect()
}

/// Validates and normalizes a slot name (e.g. `children`, `actions`, `media`, `footer`).
pub fn check_slot_name(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 40 || !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ') {
        return Err(format!("“{raw}” is not a valid slot name (letters, digits, spaces, - and _, max 40 chars)"));
    }
    Ok(s.to_owned())
}

/// Converts a linked repo component's parsed props (`RepoProp`) into Beryl variant options,
/// boolean toggles, text props, and named slot candidates.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MappedRepoProps {
    pub variants: Vec<(String, Vec<String>, String)>,
    pub booleans: Vec<(String, String)>,
    pub texts: Vec<(String, String)>,
    pub slots: Vec<String>,
}

pub fn map_repo_props(props: &[crate::repo::RepoProp]) -> MappedRepoProps {
    let mut out = MappedRepoProps::default();
    for p in props {
        let name = p.name.trim();
        if name.is_empty() || matches!(name, "className" | "class" | "style" | "key" | "ref") {
            continue;
        }
        let ty = p.ty.trim();
        let lower_ty = ty.to_ascii_lowercase();
        let clean_def = p
            .default
            .as_deref()
            .map(|d| d.trim().trim_matches(['"', '\'', '`']).to_owned())
            .unwrap_or_default();
        if name == "children" || lower_ty.contains("reactnode") || lower_ty.contains("reactelement") || lower_ty.contains("jsx.element") {
            out.slots.push(name.to_owned());
            continue;
        }
        // String literal union: `'sm' | 'md' | 'lg'` or `"default" | "tile"`
        if ty.contains('|') {
            let opts: Vec<String> = ty
                .split('|')
                .map(|part| part.trim())
                .filter(|part| {
                    (part.starts_with('\'') && part.ends_with('\''))
                        || (part.starts_with('"') && part.ends_with('"'))
                })
                .map(|part| part[1..part.len() - 1].to_owned())
                .filter(|s| name_ok(s))
                .collect();
            if opts.len() >= 2 {
                let def = if opts.contains(&clean_def) { clean_def } else { opts[0].clone() };
                out.variants.push((name.to_owned(), opts, def));
                continue;
            }
        }
        if lower_ty == "boolean" || lower_ty == "bool" || matches!(clean_def.as_str(), "true" | "false") {
            let def = if clean_def == "false" { "false".into() } else { "true".into() };
            out.booleans.push((name.to_owned(), def));
            continue;
        }
        if lower_ty.is_empty() || lower_ty.contains("string") || lower_ty.contains("number") {
            out.texts.push((name.to_owned(), clean_def));
        }
    }
    out
}

/// Checks a component against its main's layers.
pub fn validate(c: &Component, main_ids: &[String]) -> Result<(), String> {
    if c.name.trim().is_empty() || c.name.len() > 80 {
        return Err("a component needs a name of at most 80 characters".into());
    }
    let main: HashSet<&str> = main_ids.iter().map(String::as_str).collect();
    let mut seen = HashSet::new();
    let mut vars = HashSet::new();
    for p in &c.props {
        if !name_ok(&p.name) {
            return Err(format!("“{}” is not a property name (letters, digits, spaces, - and _)", p.name));
        }
        if !seen.insert(p.name.to_lowercase()) {
            return Err(format!("two properties are called {}", p.name));
        }
        match p.kind {
            PropKind::Variant => {
                if p.options.is_empty() {
                    return Err(format!("the variant property {} needs values", p.name));
                }
                if !p.options.contains(&p.default) {
                    return Err(format!("{}: the default {} is not one of its values", p.name, p.default));
                }
                if p.options.iter().any(|o| !name_ok(o)) {
                    return Err(format!("{}: values are short names", p.name));
                }
            }
            PropKind::Boolean => {
                if !matches!(p.default.as_str(), "true" | "false") {
                    return Err(format!("{}: a boolean defaults to true or false", p.name));
                }
            }
            PropKind::Text | PropKind::Swap => {}
            PropKind::Number | PropKind::Color => {
                let var = p.css_var();
                if var == "--" || !vars.insert(var.clone()) {
                    return Err(format!("{}: its CSS variable {var} is empty or taken, choose another name", p.name));
                }
                let (min, max, step, unit) = p.range();
                if p.kind == PropKind::Number && (min >= max || step <= 0.0 || unit.len() > 4 || !unit.chars().all(|c| c.is_ascii_alphabetic() || c == '%')) {
                    return Err(format!("{}: options are min, max, step and a unit, e.g. [\"0\", \"40\", \"1\", \"px\"]", p.name));
                }
                p.dial_value(&p.default)?;
            }
        }
        if !matches!(p.kind, PropKind::Variant | PropKind::Number | PropKind::Color) && p.targets.is_empty() {
            return Err(format!("{}: choose the layers it acts on", p.name));
        }
        if let Some(t) = p.targets.iter().find(|t| !main.contains(t.as_str())) {
            return Err(format!("{}: {t} is not a layer of the main component", p.name));
        }
    }
    for v in &c.variants {
        for (k, val) in &v.when {
            let Some(p) = c.props.iter().find(|p| &p.name == k && p.kind == PropKind::Variant) else {
                return Err(format!("a variant names {k}, which is not a variant property"));
            };
            if !p.options.contains(val) {
                return Err(format!("{k} has no value {val}"));
            }
        }
        check_deltas(&v.deltas, &main, "variant")?;
    }
    for s in &c.states {
        if !STATES.contains(&s.state.as_str()) {
            return Err(format!("{} is not a state ({})", s.state, STATES.join(", ")));
        }
        check_deltas(&s.deltas, &main, &s.state)?;
        if s.deltas.iter().any(|d| d.text.is_some() || d.hidden.is_some()) {
            return Err(format!("{}: states change styles only", s.state));
        }
    }
    if let Some(code) = &c.code
        && (code.path.trim().is_empty() || code.export.trim().is_empty())
    {
        return Err("a code-backed component names its file and export".into());
    }
    Ok(())
}

// ---------- resolving ----------

fn apply_delta(n: &mut NodeData, d: &Delta) {
    for (k, v) in &d.styles {
        if v.is_empty() {
            n.style.retain(|(name, _)| name != k);
        } else {
            css::set_decl(&mut n.style, k.clone(), v.clone());
        }
    }
    if let Some(t) = &d.text {
        n.text = text_runs(t);
    }
    if let Some(h) = d.hidden {
        n.hidden = h;
    }
}

/// The value an instance uses for a property.
pub fn value<'a>(p: &'a PropDef, values: &'a [(String, String)]) -> &'a str {
    values.iter().find(|(k, _)| k == &p.name).map_or(p.default.as_str(), |(_, v)| v.as_str())
}

/// The main as one instance sees it: variants that match its values, then boolean and text
/// properties. `main` is the main's subtree, root first, parents before children.
pub fn resolve(main: &[NodeData], c: &Component, values: &[(String, String)]) -> Vec<NodeData> {
    let mut nodes = main.to_vec();
    let at: HashMap<String, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.clone(), i)).collect();
    for v in &c.variants {
        let matches = v.when.iter().all(|(k, want)| c.props.iter().find(|p| &p.name == k).is_some_and(|p| value(p, values) == want));
        if matches {
            for d in &v.deltas {
                if let Some(&i) = at.get(&d.node) {
                    apply_delta(&mut nodes[i], d);
                }
            }
        }
    }
    for p in &c.props {
        let v = value(p, values);
        if p.kind.is_dial() {
            if let (Some(root), Ok(v)) = (nodes.first_mut(), p.dial_value(v)) {
                css::set_decl(&mut root.style, p.css_var(), p.css_value(&v));
            }
            continue;
        }
        for t in &p.targets {
            let Some(&i) = at.get(t) else { continue };
            match p.kind {
                PropKind::Boolean if v == "false" => nodes[i].hidden = true,
                PropKind::Text if !v.is_empty() => nodes[i].text = text_runs(v),
                _ => {}
            }
        }
    }
    nodes
}

/// Puts `with` (another component's resolved main) in place of `target`'s subtree. The swapped
/// root keeps `target`'s id (so the instance's layer stays), its layers get ids `target~node`.
pub fn swap_in(nodes: Vec<NodeData>, target: &str, with: &[NodeData]) -> Vec<NodeData> {
    let Some(t) = nodes.iter().find(|n| n.id == target).cloned() else { return nodes };
    let drop: HashSet<String> = subtree_ids(&nodes, target);
    let Some(root) = with.first() else { return nodes };
    let rename = |id: &str| if id == root.id { target.to_owned() } else { format!("{target}~{id}") };
    let mut out: Vec<NodeData> = Vec::with_capacity(nodes.len() + with.len());
    for n in nodes {
        if n.id == target {
            for w in with {
                let mut c = w.clone();
                c.id = rename(&w.id);
                if w.id == root.id {
                    c.parent = t.parent.clone();
                    c.order = t.order.clone();
                    c.name = t.name.clone().or(c.name);
                } else {
                    c.parent = w.parent.as_deref().map(rename);
                }
                set_link(&mut c, l::COMPONENT, None);
                out.push(c);
            }
        } else if !drop.contains(&n.id) {
            out.push(n);
        }
    }
    out
}

/// Ids of `id` and everything under it in a parents-first list.
pub fn subtree_ids(nodes: &[NodeData], id: &str) -> HashSet<String> {
    let mut set = HashSet::from([id.to_owned()]);
    for n in nodes {
        if let Some(p) = &n.parent
            && set.contains(p)
        {
            set.insert(n.id.clone());
        }
    }
    set
}

// ---------- reconciling ----------

/// What to write to bring one instance in line with its resolved main.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Whole nodes to write (new ones and changed ones).
    pub put: Vec<NodeData>,
    /// Nodes to delete (with everything under them, already expanded).
    pub delete: Vec<String>,
}

fn keep(field: &str, from: &NodeData, into: &mut NodeData) {
    match field {
        "text" => into.text = from.text.clone(),
        "name" => into.name = from.name.clone(),
        "hidden" => into.hidden = from.hidden,
        "mat" => into.mat = from.mat.clone(),
        "role" => into.role = from.role.clone(),
        f => {
            if let Some(k) = f.strip_prefix("style:") {
                match from.style.iter().find(|(n, _)| n == k) {
                    Some((_, v)) => css::set_decl(&mut into.style, k.to_owned(), v.clone()),
                    None => into.style.retain(|(n, _)| n != k),
                }
            } else if let Some(k) = f.strip_prefix("attr:") {
                into.attrs.retain(|(n, _)| n != k);
                if let Some(a) = from.attrs.iter().find(|(n, _)| n == k) {
                    into.attrs.push(a.clone());
                }
            }
        }
    }
}

fn strip_component_links(n: &mut NodeData) {
    n.link.retain(|(k, _)| {
        !matches!(k.as_str(), l::COMPONENT | l::INSTANCE | l::SRC | l::OV | l::BEHAVIOUR | l::STATE) && !k.starts_with(l::PROP)
    });
}

/// Brings an instance (`inst`: its subtree, root first) in line with `resolved` (the main as
/// this instance sees it, root first, parents before children). Overridden fields, the root's
/// placement, slot contents and layers the instance added itself are kept.
pub fn reconcile(
    cid: &str,
    behaviour: Option<Behaviour>,
    inst: &[NodeData],
    resolved: &[NodeData],
    fresh: &mut dyn FnMut() -> String,
) -> Plan {
    let mut plan = Plan::default();
    let (Some(iroot), Some(mroot)) = (inst.first(), resolved.first()) else { return plan };
    let inst_ids: HashSet<&str> = inst.iter().map(|n| n.id.as_str()).collect();
    // Instance layers under a slot are the instance's own, also under a layer whose main layer
    // has just become a slot (what the instance had there stays as its content).
    let main_slots: HashSet<&str> = resolved.iter().filter(|m| link(m, l::SLOT).is_some()).map(|m| m.id.as_str()).collect();
    let is_slot = |x: &NodeData| link(x, l::SLOT).is_some() || link(x, l::SRC).is_some_and(|s| main_slots.contains(s));
    let mut slot_content: HashSet<String> = HashSet::new();
    for n in inst.iter().skip(1) {
        if let Some(p) = &n.parent
            && (slot_content.contains(p) || inst.iter().any(|x| &x.id == p && is_slot(x)))
            && inst_ids.contains(p.as_str())
        {
            slot_content.insert(n.id.clone());
        }
    }
    let by_src: HashMap<&str, &NodeData> = inst
        .iter()
        .skip(1)
        .filter(|n| !slot_content.contains(&n.id))
        .filter_map(|n| link(n, l::SRC).map(|s| (s, n)))
        .collect();
    let mut main_slot_content: HashSet<&str> = HashSet::new();
    for m in resolved.iter().skip(1) {
        if let Some(p) = &m.parent
            && (main_slot_content.contains(p.as_str()) || resolved.iter().any(|x| &x.id == p && link(x, l::SLOT).is_some()))
        {
            main_slot_content.insert(m.id.as_str());
        }
    }
    let mut map: HashMap<&str, String> = HashMap::new();
    let mut wanted: HashSet<&str> = HashSet::new();
    for m in resolved {
        let is_root = m.id == mroot.id;
        if !is_root && main_slot_content.contains(m.id.as_str()) {
            // Default slot content arrives when the instance is made (`materialize`), never later.
            continue;
        }
        let existing: Option<&NodeData> = if is_root { Some(iroot) } else { by_src.get(m.id.as_str()).copied() };
        let id = existing.map_or_else(&mut *fresh, |e| e.id.clone());
        let parent = if is_root {
            iroot.parent.clone()
        } else {
            match m.parent.as_deref().and_then(|p| map.get(p)) {
                Some(p) => Some(p.clone()),
                None => continue,
            }
        };
        let mut d = m.clone();
        d.id = id.clone();
        d.parent = parent;
        d.root = iroot.root.clone();
        strip_component_links(&mut d);
        if is_root {
            d.order = iroot.order.clone();
            d.kind = iroot.kind;
            set_link(&mut d, l::INSTANCE, Some(cid));
            set_link(&mut d, l::BEHAVIOUR, behaviour.map(Behaviour::as_str));
            for (k, v) in &iroot.link {
                if k.starts_with(l::PROP) || k == l::STATE {
                    set_link(&mut d, k, Some(v));
                }
            }
            d.style.retain(|(k, _)| !PLACEMENT.contains(&k.as_str()));
            for (k, v) in &iroot.style {
                if PLACEMENT.contains(&k.as_str()) {
                    css::set_decl(&mut d.style, k.clone(), v.clone());
                }
            }
            d.name = iroot.name.clone().or(d.name);
        } else {
            set_link(&mut d, l::SRC, Some(&m.id));
        }
        if let Some(e) = existing {
            d.locked = e.locked;
            let ov = overrides(e);
            for f in &ov {
                keep(f, e, &mut d);
            }
            set_link(&mut d, l::OV, link(e, l::OV));
            if e != &d {
                plan.put.push(d);
            }
        } else {
            plan.put.push(d);
        }
        map.insert(m.id.as_str(), id);
        wanted.insert(m.id.as_str());
    }
    // Layers whose main layer is gone go too, with what is under them.
    let mut gone: HashSet<String> = HashSet::new();
    for n in inst.iter().skip(1) {
        if slot_content.contains(&n.id) {
            continue;
        }
        if let Some(s) = link(n, l::SRC)
            && !wanted.contains(s)
        {
            gone.insert(n.id.clone());
        }
    }
    for n in inst.iter().skip(1) {
        if let Some(p) = &n.parent
            && gone.contains(p)
        {
            gone.insert(n.id.clone());
        }
    }
    let mut gone: Vec<String> = gone.into_iter().collect();
    gone.sort();
    plan.delete = gone;
    plan
}

/// A first materialization: every layer of the resolved main, slot defaults included, under
/// `parent` at `order` in `frame`.
/// Where a new instance goes: its parent, the frame it is in, its order among siblings.
#[derive(Debug, Clone, Copy)]
pub struct At<'a> {
    pub parent: &'a str,
    pub frame: &'a str,
    pub order: &'a str,
}

pub fn materialize(
    cid: &str,
    behaviour: Option<Behaviour>,
    resolved: &[NodeData],
    at: At<'_>,
    values: &[(String, String)],
    fresh: &mut dyn FnMut() -> String,
) -> Vec<NodeData> {
    let At { parent, frame, order } = at;
    let Some(mroot) = resolved.first() else { return Vec::new() };
    let mut map: HashMap<&str, String> = HashMap::new();
    let mut out = Vec::with_capacity(resolved.len());
    for m in resolved {
        let id = fresh();
        let mut d = m.clone();
        d.id = id.clone();
        d.root = Some(frame.to_owned());
        strip_component_links(&mut d);
        if m.id == mroot.id {
            d.parent = Some(parent.to_owned());
            d.order = order.to_owned();
            set_link(&mut d, l::INSTANCE, Some(cid));
            set_link(&mut d, l::BEHAVIOUR, behaviour.map(Behaviour::as_str));
            for (k, v) in values {
                set_link(&mut d, &format!("{}{k}", l::PROP), Some(v));
            }
            // A new instance starts where the main's flow puts it (flex, grid), never at its
            // absolute offsets; from then on its placement is its own.
            d.style.retain(|(k, _)| !OFFSETS.contains(&k.as_str()));
        } else {
            let Some(p) = m.parent.as_deref().and_then(|p| map.get(p)) else { continue };
            d.parent = Some(p.clone());
            set_link(&mut d, l::SRC, Some(&m.id));
        }
        map.insert(m.id.as_str(), id);
        out.push(d);
    }
    out
}

/// An instance's overrides as deltas on its main's layers (for saving them as a variant or a
/// state). States keep styles only. Placement on the root is never captured.
pub fn capture(main: &str, inst: &[NodeData], styles_only: bool) -> Vec<Delta> {
    let mut out = Vec::new();
    for (i, n) in inst.iter().enumerate() {
        let target = if i == 0 { main.to_owned() } else {
            match link(n, l::SRC) {
                Some(s) => s.to_owned(),
                None => continue,
            }
        };
        let mut d = Delta { node: target, ..Delta::default() };
        for f in overrides(n) {
            if let Some(k) = f.strip_prefix("style:") {
                if i == 0 && PLACEMENT.contains(&k) {
                    continue;
                }
                let v = n.style.iter().find(|(name, _)| name == k).map(|(_, v)| v.clone()).unwrap_or_default();
                d.styles.push((k.to_owned(), v));
            } else if !styles_only && f == "text" {
                d.text = Some(text_of(n));
            } else if !styles_only && f == "hidden" {
                d.hidden = Some(n.hidden);
            }
        }
        if !d.styles.is_empty() || d.text.is_some() || d.hidden.is_some() {
            out.push(d);
        }
    }
    out
}

/// Merges `new` deltas into `into`: a later value for the same layer and property wins.
pub fn merge_deltas(into: &mut Vec<Delta>, new: Vec<Delta>) {
    for d in new {
        match into.iter_mut().find(|x| x.node == d.node) {
            Some(x) => {
                for (k, v) in d.styles {
                    x.styles.retain(|(n, _)| n != &k);
                    x.styles.push((k, v));
                }
                if d.text.is_some() {
                    x.text = d.text;
                }
                if d.hidden.is_some() {
                    x.hidden = d.hidden;
                }
            }
            None => into.push(d),
        }
    }
}

// ---------- states as CSS ----------

fn pseudo(state: &str) -> Option<&'static str> {
    Some(match state {
        "hover" => ":hover",
        "focus" => ":focus-visible",
        "pressed" => ":active",
        _ => return None,
    })
}

/// Every component's states as CSS for frames: `[data-b-instance]` roots, `[data-b-src]` layers.
/// The values win over the layers' inline styles (`!important`).
pub fn states_css(components: &[Component]) -> String {
    let mut out = String::new();
    for c in components {
        for s in &c.states {
            let root = format!("[data-b-instance=\"{}\"]", c.id);
            let mut conds = vec![format!("{root}[data-b-state=\"{}\"]", s.state)];
            if let Some(p) = pseudo(&s.state) {
                conds.insert(0, format!("{root}{p}"));
                if s.state == "focus" {
                    conds.push(format!("{root}:focus-within"));
                }
            }
            for d in &s.deltas {
                let decls: Vec<String> = d
                    .styles
                    .iter()
                    .filter(|(_, v)| !v.is_empty())
                    .filter_map(|(k, v)| css::validate(k, v).ok())
                    .map(|(k, v)| format!("{k}:{v} !important"))
                    .collect();
                if decls.is_empty() {
                    continue;
                }
                let sel: Vec<String> = conds
                    .iter()
                    .map(|c0| if d.node == c.main { c0.clone() } else { format!("{c0} [data-b-src=\"{}\"]", d.node) })
                    .collect();
                out.push_str(&format!("{}{{{}}}", sel.join(","), decls.join(";")));
            }
        }
    }
    out
}

/// What makes instances with a behaviour work outside Beryl (exports): the same rules as the
/// canvas runtime's live mode, in a few lines of dependency-free script.
pub const BEHAVIOUR_JS: &str = r#"(()=>{const S=(e,s)=>{if(s)e.setAttribute('data-b-state',s);else e.removeAttribute('data-b-state')};document.addEventListener('click',ev=>{const r=ev.target.closest('[data-b-behaviour]');if(!r)return;const b=r.dataset.bBehaviour;if(b==='switch'||b==='checkbox'){const on=r.dataset.bState!=='checked';S(r,on?'checked':'');r.setAttribute('aria-checked',String(on))}else if(b==='tabs'){const t=ev.target.closest('[data-b-behaviour] > *');if(t&&t.parentElement===r){for(const c of r.children){S(c,c===t?'selected':'');c.setAttribute('aria-selected',String(c===t))}}}else if(b==='select'||b==='dialog'){S(r,r.dataset.bState==='open'?'':'open')}});document.addEventListener('keydown',ev=>{const r=ev.target.closest&&ev.target.closest('[data-b-behaviour]');if(!r)return;if(ev.key==='Escape'&&r.dataset.bState==='open')S(r,'');if((ev.key===' '||ev.key==='Enter')&&ev.target===r&&r.dataset.bBehaviour!=='textfield'){ev.preventDefault();r.click()}if(r.dataset.bBehaviour==='slider'&&(ev.key==='ArrowRight'||ev.key==='ArrowLeft')){const v=Math.max(0,Math.min(100,Number(r.getAttribute('aria-valuenow')||50)+(ev.key==='ArrowRight'?5:-5)));r.setAttribute('aria-valuenow',String(v));r.style.setProperty('--b-value',String(v))}})})()"#;

/// Pairs an instance's layers with its main's (both root first, parents before children) by
/// their place in the tree: same tag, kind and drawing, same number of children. Under a slot
/// the instance's layers are its own and are not paired. `Err` names the main layer where the
/// trees part.
pub fn pair_trees<'a>(inst: &'a [NodeData], main: &'a [NodeData]) -> Result<Vec<(&'a NodeData, &'a NodeData)>, String> {
    fn kids(nodes: &[NodeData]) -> HashMap<&str, Vec<&NodeData>> {
        let mut out: HashMap<&str, Vec<&NodeData>> = HashMap::new();
        for n in nodes.iter().skip(1) {
            if let Some(p) = n.parent.as_deref() {
                out.entry(p).or_default().push(n);
            }
        }
        for v in out.values_mut() {
            v.sort_by(|a, b| a.order.cmp(&b.order));
        }
        out
    }
    fn walk<'a>(
        i: &'a NodeData,
        m: &'a NodeData,
        ik: &HashMap<&'a str, Vec<&'a NodeData>>,
        mk: &HashMap<&'a str, Vec<&'a NodeData>>,
        out: &mut Vec<(&'a NodeData, &'a NodeData)>,
    ) -> Result<(), String> {
        // A drawing has no override of its own: a different one cannot be kept.
        if i.tag != m.tag || i.kind != m.kind || i.svg != m.svg {
            return Err(m.id.clone());
        }
        out.push((i, m));
        // A slot holds each instance's own layers, whatever they are.
        if link(m, l::SLOT).is_some() {
            return Ok(());
        }
        let (a, b) = (ik.get(i.id.as_str()).map_or(&[][..], Vec::as_slice), mk.get(m.id.as_str()).map_or(&[][..], Vec::as_slice));
        if a.len() != b.len() {
            return Err(m.id.clone());
        }
        a.iter().zip(b).try_for_each(|(x, y)| walk(x, y, ik, mk, out))
    }
    let (Some(ir), Some(mr)) = (inst.first(), main.first()) else { return Err(String::new()) };
    let (ik, mk) = (kids(inst), kids(main));
    let mut out = Vec::with_capacity(inst.len());
    walk(ir, mr, &ik, &mk, &mut out)?;
    Ok(out)
}

/// What variant layers `variant` change on main layers `main` (both root first), as deltas on
/// the main's layers: styles (an empty value drops one), text and visibility. `None` when the
/// variant differs in a way a delta cannot hold (its layers, a drawing, attributes, styled runs).
/// The root's placement is the variant's own and is left out.
pub fn variant_deltas(variant: &[NodeData], main: &[NodeData]) -> Option<Vec<Delta>> {
    let pairs = pair_trees(variant, main).ok()?;
    let mut out = Vec::new();
    for (i, (v, m)) in pairs.iter().enumerate() {
        if v.attrs != m.attrs || v.mat != m.mat || v.role != m.role {
            return None;
        }
        let mut d = Delta { node: m.id.clone(), ..Delta::default() };
        let mut keys: Vec<&str> = v.style.iter().chain(&m.style).map(|(k, _)| k.as_str()).collect();
        keys.sort_unstable();
        keys.dedup();
        for k in keys {
            if i == 0 && PLACEMENT.contains(&k) {
                continue;
            }
            let get = |n: &NodeData| n.style.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
            if get(v) != get(m) {
                d.styles.push((k.to_owned(), get(v).unwrap_or_default()));
            }
        }
        if v.text != m.text {
            let plain = text_of(v);
            if text_runs(&plain) != v.text {
                return None;
            }
            d.text = Some(plain);
        }
        if v.hidden != m.hidden {
            d.hidden = Some(v.hidden);
        }
        if !d.styles.is_empty() || d.text.is_some() || d.hidden.is_some() {
            out.push(d);
        }
    }
    Some(out)
}

/// The override fields that make instance layer `n` look as it does over main layer `m`.
/// The root's placement is always its own and never an override.
pub fn differences(n: &NodeData, m: &NodeData, is_root: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut keys: Vec<&str> = n.style.iter().chain(&m.style).map(|(k, _)| k.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    for k in keys {
        if is_root && PLACEMENT.contains(&k) {
            continue;
        }
        let get = |d: &NodeData| d.style.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
        if get(n) != get(m) {
            out.push(format!("style:{k}"));
        }
    }
    let mut attrs: Vec<&str> = n.attrs.iter().chain(&m.attrs).map(|(k, _)| k.as_str()).collect();
    attrs.sort_unstable();
    attrs.dedup();
    for k in attrs {
        let get = |d: &NodeData| d.attrs.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
        if get(n) != get(m) {
            out.push(format!("attr:{k}"));
        }
    }
    if n.text != m.text {
        out.push("text".into());
    }
    if n.hidden != m.hidden {
        out.push("hidden".into());
    }
    if n.mat != m.mat {
        out.push("mat".into());
    }
    if n.role != m.role {
        out.push("role".into());
    }
    if !is_root && n.name != m.name {
        out.push("name".into());
    }
    out.sort();
    out
}

/// Plain text of a node, for summaries.
pub fn text_of(n: &NodeData) -> String {
    n.text.iter().map(|r: &Run| r.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    fn node(id: &str, parent: Option<&str>, order: &str) -> NodeData {
        let mut n = NodeData::new(id, Kind::El, "div");
        n.parent = parent.map(Into::into);
        n.root = Some("F".into());
        n.order = order.into();
        n
    }

    fn button() -> (Component, Vec<NodeData>) {
        let mut root = node("m", Some("F"), "a");
        root.style = vec![("background".into(), "blue".into()), ("left".into(), "10px".into())];
        set_link(&mut root, l::COMPONENT, Some("c1"));
        let mut label = node("ml", Some("m"), "a");
        label.kind = Kind::Text;
        label.text = text_runs("Buy");
        let icon = node("mi", Some("m"), "b");
        let c = Component {
            id: "c1".into(),
            name: "Button".into(),
            page: "p".into(),
            main: "m".into(),
            description: None,
            props: vec![
                PropDef { name: "Size".into(), kind: PropKind::Variant, default: "md".into(), options: vec!["md".into(), "lg".into()], targets: vec![] },
                PropDef { name: "Icon".into(), kind: PropKind::Boolean, default: "true".into(), options: vec![], targets: vec!["mi".into()] },
                PropDef { name: "Label".into(), kind: PropKind::Text, default: String::new(), options: vec![], targets: vec!["ml".into()] },
            ],
            variants: vec![Variant {
                when: vec![("Size".into(), "lg".into())],
                deltas: vec![Delta { node: "m".into(), styles: vec![("padding".into(), "16px".into())], ..Delta::default() }],
            }],
            states: vec![StateDef {
                state: "hover".into(),
                deltas: vec![Delta { node: "ml".into(), styles: vec![("color".into(), "red".into())], ..Delta::default() }],
            }],
            behaviour: Some(Behaviour::Button),
            code: None,
            library: None,
            updated: 0,
            by: None,
        };
        (c, vec![root, label, icon])
    }

    fn ids() -> impl FnMut() -> String {
        let mut i = 0;
        move || {
            i += 1;
            format!("n{i}")
        }
    }

    #[test]
    fn components_validate_against_their_main() {
        let (c, main) = button();
        let main_ids: Vec<String> = main.iter().map(|n| n.id.clone()).collect();
        assert_eq!(validate(&c, &main_ids), Ok(()));
        let mut bad = c.clone();
        bad.props[0].default = "xl".into();
        assert!(validate(&bad, &main_ids).unwrap_err().contains("not one of its values"));
        let mut bad = c.clone();
        bad.props[1].targets = vec!["nope".into()];
        assert!(validate(&bad, &main_ids).is_err());
        let mut bad = c.clone();
        bad.states[0].state = "wiggle".into();
        assert!(validate(&bad, &main_ids).is_err());
        let mut bad = c;
        bad.states[0].deltas[0].styles = vec![("color".into(), "url(javascript:1)".into())];
        assert!(validate(&bad, &main_ids).is_err());
    }

    #[test]
    fn an_instance_follows_its_main_but_keeps_what_it_overrode() {
        let (c, mut main) = button();
        let values = vec![("Size".to_owned(), "lg".to_owned()), ("Label".to_owned(), "Go".to_owned())];
        let mut fresh = ids();
        let resolved = resolve(&main, &c, &values);
        let mut inst = materialize("c1", c.behaviour, &resolved, At { parent: "P", frame: "F", order: "z" }, &values, &mut fresh);
        assert_eq!(inst.len(), 3);
        let root = &inst[0];
        assert_eq!(link(root, l::INSTANCE), Some("c1"));
        assert_eq!(link(root, l::BEHAVIOUR), Some("button"));
        assert!(root.style.iter().any(|(k, v)| k == "padding" && v == "16px"), "the lg variant applies");
        assert!(!root.style.iter().any(|(k, _)| k == "left"), "placement is the instance's own");
        assert_eq!(text_of(&inst[1]), "Go");
        assert_eq!(link(&inst[1], l::SRC), Some("ml"));

        // The instance overrides its label's colour; the main changes colour and background.
        css::set_decl(&mut inst[1].style, "color".into(), "green".into());
        set_link(&mut inst[1], l::OV, Some("style:color"));
        main[0].style.push(("border-radius".into(), "8px".into()));
        main[1].style.push(("color".into(), "black".into()));
        main[1].style.push(("font-weight".into(), "600".into()));
        let plan = reconcile("c1", c.behaviour, &inst, &resolve(&main, &c, &values), &mut fresh);
        assert!(plan.delete.is_empty());
        let label = plan.put.iter().find(|n| n.id == inst[1].id).expect("label changed");
        assert!(label.style.contains(&("color".into(), "green".into())), "{:?}", label.style);
        assert!(label.style.contains(&("font-weight".into(), "600".into())));
        let root = plan.put.iter().find(|n| n.id == inst[0].id).expect("root changed");
        assert!(root.style.contains(&("border-radius".into(), "8px".into())));
        assert_eq!(root.parent.as_deref(), Some("P"));

        // A layer removed from the main goes; one added arrives under the right parent.
        main.retain(|n| n.id != "mi");
        main.push(node("mb", Some("m"), "c"));
        let plan = reconcile("c1", c.behaviour, &inst, &resolve(&main, &c, &values), &mut fresh);
        assert_eq!(plan.delete, vec![inst[2].id.clone()]);
        let added = plan.put.iter().find(|n| link(n, l::SRC) == Some("mb")).expect("added");
        assert_eq!(added.parent.as_deref(), Some(inst[0].id.as_str()));
    }

    #[test]
    fn boolean_props_hide_and_slots_keep_their_content() {
        let (c, mut main) = button();
        set_link(&mut main[2], l::SLOT, Some("icon"));
        main.push(node("mdef", Some("mi"), "a"));
        let mut fresh = ids();
        let off = vec![("Icon".to_owned(), "false".to_owned())];
        let inst = materialize("c1", None, &resolve(&main, &c, &off), At { parent: "P", frame: "F", order: "z" }, &off, &mut fresh);
        assert!(inst[2].hidden, "Icon=false hides the icon");
        assert_eq!(inst.len(), 4, "the slot's default content arrives with the instance");
        // The instance puts its own content in the slot; syncing keeps it and the default copy.
        let mut mine = node("own", Some(&inst[2].id), "b");
        mine.root = Some("F".into());
        let mut with_own = inst.clone();
        with_own.push(mine);
        main.push(node("mdef2", Some("mi"), "b"));
        let plan = reconcile("c1", None, &with_own, &resolve(&main, &c, &off), &mut fresh);
        assert!(plan.delete.is_empty(), "{:?}", plan.delete);
        assert!(plan.put.iter().all(|n| n.parent.as_deref() != Some(inst[2].id.as_str())), "slot content is the instance's");
    }

    #[test]
    fn swapping_replaces_a_nested_layer_and_states_become_css() {
        let (c, main) = button();
        let mut star = node("s", Some("F"), "a");
        star.tag = "svg".into();
        let star_kid = node("sk", Some("s"), "a");
        let swapped = swap_in(main.clone(), "mi", &[star, star_kid]);
        assert_eq!(swapped.iter().find(|n| n.id == "mi").unwrap().tag, "svg");
        assert!(swapped.iter().any(|n| n.id == "mi~sk" && n.parent.as_deref() == Some("mi")));
        let css = states_css(&[c]);
        assert!(css.contains("[data-b-instance=\"c1\"]:hover [data-b-src=\"ml\"]"), "{css}");
        assert!(css.contains("[data-b-instance=\"c1\"][data-b-state=\"hover\"] [data-b-src=\"ml\"]"), "{css}");
        assert!(css.contains("color:red !important"), "{css}");
    }
}
