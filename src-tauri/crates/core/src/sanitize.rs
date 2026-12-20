// SPDX-License-Identifier: AGPL-3.0-only
//! The write path's front half: html5ever parses a fragment, the sanitizer keeps what a static
//! frame may hold (D-010), `<style>` rules and Tailwind classes become inline declarations, and
//! every change is reported in `dropped`. Nothing is removed silently.
//!
//! The tag, attribute and source rules are ported from Synara
//! (apps/server/src/designCanvasLayers.ts and packages/shared/src/designCanvasLayers.ts,
//! MIT, Copyright (c) 2026 T3 Tools Inc. and Emanuele Di Pietro); see NOTICE.

use crate::css;
use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, QualName, local_name, ns, parse_fragment};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::collections::BTreeSet;

/// HTML tags kept as they are.
pub const HTML_TAGS: &[&str] = &[
    "div", "span", "p", "h1", "h2", "h3", "h4", "h5", "h6", "main", "section", "article", "header", "footer",
    "nav", "aside", "ul", "ol", "li", "dl", "dt", "dd", "table", "thead", "tbody", "tfoot", "tr", "th", "td",
    "caption", "colgroup", "col", "br", "hr", "pre", "code", "blockquote", "strong", "em", "b", "i", "u", "s",
    "small", "sub", "sup", "mark", "label", "button", "input", "textarea", "select", "option", "optgroup",
    "progress", "meter", "details", "summary", "figure", "figcaption", "img", "a",
];

/// Elements that never hold children.
pub const VOID_TAGS: &[&str] = &["br", "hr", "col", "img", "input"];

const ATTRIBUTES: &[&str] = &[
    "id", "title", "role", "aria-label", "aria-hidden", "aria-labelledby", "aria-describedby", "alt", "width",
    "height", "colspan", "rowspan", "type", "value", "placeholder", "checked", "disabled", "selected", "min",
    "max", "step", "open", "for", "name", "tabindex", "lang", "dir",
];

/// Removed with everything inside them, and why.
fn removed_reason(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "script" | "noscript" | "template" => "scripts never run on the canvas",
        "iframe" | "frame" | "frameset" | "object" | "embed" | "applet" | "param" | "portal" | "fencedframe" => {
            "embedded documents never load on the canvas"
        }
        "head" | "title" | "meta" | "link" | "base" | "basefont" | "bgsound" => "document metadata is not part of a frame",
        "source" | "track" | "video" | "audio" => "media never loads on the canvas",
        "map" | "area" => "image maps are not supported",
        "datalist" | "noembed" | "noframes" => "it is never shown",
        "wbr" | "keygen" => "it draws nothing",
        _ => return None,
    })
}

/// Tags with no layer of their own, stored as a neutral tag with their content.
fn mapped_tag(tag: &str) -> &'static str {
    match tag {
        "abbr" | "acronym" | "bdi" | "bdo" | "big" | "blink" | "cite" | "data" | "del" | "dfn" | "font" | "ins"
        | "kbd" | "nobr" | "output" | "picture" | "q" | "rp" | "rt" | "ruby" | "samp" | "slot" | "strike"
        | "time" | "tt" | "var" => "span",
        "menu" | "dir" => "ul",
        "xmp" | "listing" | "plaintext" => "pre",
        _ => "div",
    }
}

/// The look a mapped tag loses, as declarations it keeps.
fn mapped_look(tag: &str) -> &'static [(&'static str, &'static str)] {
    match tag {
        "kbd" | "samp" | "tt" => &[("font-family", "monospace")],
        "cite" | "dfn" | "var" | "address" => &[("font-style", "italic")],
        "del" | "strike" => &[("text-decoration-line", "line-through")],
        "ins" => &[("text-decoration-line", "underline")],
        "big" => &[("font-size", "larger")],
        "center" => &[("text-align", "center")],
        "nobr" => &[("white-space", "nowrap")],
        _ => &[],
    }
}

pub const SVG_TAGS: &[&str] = &[
    "svg", "g", "defs", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "linearGradient",
    "radialGradient", "stop", "clipPath", "mask", "title", "desc", "symbol", "text", "tspan",
];

fn svg_reason(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "script" => "scripts never run on the canvas",
        "foreignObject" => "it would embed HTML inside the SVG",
        "style" => "SVG stylesheets are not supported; use presentation attributes or inline styles",
        "use" => "references to other content are not supported",
        "image" | "feImage" => "images inside an SVG are not supported; use an img layer with a canvas asset",
        "a" => "links are not supported",
        "iframe" | "embed" | "object" => "embedded documents are not supported",
        "animate" | "animateMotion" | "animateTransform" | "animateColor" | "set" => "frames are static",
        "filter" => "SVG filters are not supported; use the CSS filter property",
        _ => return None,
    })
}

/// Written by most SVG exporters and inert: dropped without a report.
fn svg_silent(tag: &str) -> bool {
    matches!(tag, "metadata") || tag.contains(':')
}

/// One sanitized element of a parsed fragment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FragEl {
    pub tag: String,
    /// Kept attributes, sorted by name.
    pub attrs: Vec<(String, String)>,
    /// Final declarations: stylesheet rules, then classes, then the style attribute.
    pub style: Vec<(String, String)>,
    pub classes: Vec<String>,
    /// An incoming `data-b-id` with the right shape.
    pub bid: Option<String>,
    pub name: Option<String>,
    pub role: Option<String>,
    /// Material settings from `data-b-material` ("kind: shader; shader: warp; speed: 12"),
    /// checked like apply_ops' set_material.
    pub mat: Vec<(String, String)>,
    /// Sanitized SVG markup when this is an `<svg>`.
    pub svg: Option<String>,
    pub children: Vec<Frag>,
    /// The source tag, before mapping (for stylesheet matching).
    pub source_tag: String,
    inline_style: Vec<(String, String)>,
    sheet_style: Vec<(u32, u32, String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Frag {
    El(Box<FragEl>),
    Text(String),
}

/// What the sanitizer changed, grouped the way agents read it best.
#[derive(Default)]
pub struct Notes {
    replaced: BTreeSet<String>,
    removed: BTreeSet<String>,
    links: BTreeSet<String>,
    sources: BTreeSet<String>,
    handlers: BTreeSet<String>,
    attributes: BTreeSet<String>,
    css: BTreeSet<String>,
    classes: BTreeSet<String>,
    variants: BTreeSet<String>,
    rules: BTreeSet<String>,
    svg: BTreeSet<String>,
    material: BTreeSet<String>,
}

fn list(items: &BTreeSet<String>) -> String {
    let mut s = items.iter().take(10).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > 10 {
        s.push_str(&format!(", and {} more", items.len() - 10));
    }
    s
}

impl Notes {
    fn attribute(&mut self, tag: &str, name: &str) {
        let item = format!("{name} on <{tag}>");
        if name == "href" {
            self.links.insert(item);
        } else if matches!(
            name,
            "src" | "srcset" | "poster" | "background" | "data" | "lowsrc" | "dynsrc" | "formaction" | "action"
        ) {
            self.sources.insert(item);
        } else if name.starts_with("on") {
            self.handlers.insert(item);
        } else {
            self.attributes.insert(item);
        }
    }

    /// One line per kind of change.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut add = |set: &BTreeSet<String>, head: &str| {
            if !set.is_empty() {
                out.push(format!("{head}: {}", list(set)));
            }
        };
        add(&self.replaced, "Replaced tags the canvas has no layer for, keeping their content");
        add(&self.removed, "Dropped tags with everything inside them");
        add(&self.links, "Dropped link targets (links never navigate on the canvas)");
        add(
            &self.sources,
            "Dropped external sources (only an img src loads, and only beryl-asset:ID or data:image)",
        );
        add(&self.handlers, "Dropped event handlers (scripts never run on the canvas)");
        add(&self.attributes, "Dropped attributes canvas layers do not keep");
        add(&self.css, "Dropped CSS declarations");
        add(&self.classes, "Dropped classes Beryl cannot compile to inline styles");
        add(&self.variants, "Dropped class variants (hover:, md:, dark:… have no inline form)");
        add(&self.rules, "Dropped stylesheet rules Beryl cannot inline");
        add(&self.svg, "Dropped SVG parts");
        add(&self.material, "Dropped data-b-material settings");
        out
    }
}

/// The result of parsing a fragment.
#[derive(Debug, Default)]
pub struct Parsed {
    pub roots: Vec<Frag>,
    pub dropped: Vec<String>,
}

/// `data-b-material="kind: shader; shader: warp; colors: #0b0913, #2a1e47; speed: 12"`: the
/// settings set_material takes, as CSS-like declarations. A shader or preset alone implies its
/// kind. Returns the checked settings and a note for each refused one.
pub fn material_attr(v: &str) -> (Vec<(String, String)>, Vec<String>) {
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for decl in v.split(';').map(str::trim).filter(|d| !d.is_empty()) {
        let Some((k, val)) = decl.split_once(':') else {
            bad.push(format!("{decl:?} (write name: value)"));
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        if !crate::material::known(&k) {
            bad.push(format!("{k:?} is not a material setting"));
            continue;
        }
        match crate::material::check(&k, val) {
            Ok(val) => out.push((k, val)),
            Err(e) => bad.push(e),
        }
    }
    if out.iter().any(|(k, _)| k == "shader") && !out.iter().any(|(k, _)| k == "kind") {
        out.push(("kind".into(), "shader".into()));
    }
    out.sort();
    (out, bad)
}

fn qual_local(name: &QualName) -> String {
    name.local.to_string()
}

fn is_svg_ns(name: &QualName) -> bool {
    name.ns == ns!(svg)
}

fn text_of(h: &Handle) -> String {
    let mut s = String::new();
    for c in h.children.borrow().iter() {
        if let NodeData::Text { contents } = &c.data {
            s.push_str(&contents.borrow());
        }
    }
    s
}

/// Whether a layer may carry attribute `name="value"` (set_attributes uses the same rules).
pub fn attr_allowed(tag: &str, name: &str, value: &str) -> bool {
    if name.starts_with("data-b-") {
        return false;
    }
    if name == "src" {
        return tag == "img" && img_src_ok(value.trim());
    }
    plain_attr(name)
}

/// The attributes a layer keeps, whatever its tag: the list, every ARIA attribute and data-*.
fn plain_attr(name: &str) -> bool {
    ATTRIBUTES.contains(&name)
        // Every ARIA attribute (aria-selected, aria-expanded, aria-controls…): tabs and
        // disclosures keep their accessibility through to code.
        || (name.starts_with("aria-") && name.len() > 5 && name[5..].bytes().all(|b| b.is_ascii_lowercase()))
        || (name.starts_with("data-")
            && name.len() > 5
            && name[5..].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.:-".contains(&b)))
}

fn img_src_ok(v: &str) -> bool {
    if let Some(id) = v.strip_prefix("beryl-asset:") {
        return !id.is_empty()
            && id.len() <= 80
            && !id.contains("..")
            && id.as_bytes()[0].is_ascii_alphanumeric()
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.');
    }
    // An SVG picture: safe in <img>, where its scripts never run and it loads nothing else.
    if let Some(rest) = v.strip_prefix("data:image/svg+xml") {
        let data = rest.strip_prefix(";base64,").or_else(|| rest.strip_prefix(";utf8,")).or_else(|| rest.strip_prefix(";charset=utf-8,")).or_else(|| rest.strip_prefix(','));
        return data.is_some_and(|d| !d.is_empty() && d.len() <= 2 * 1024 * 1024);
    }
    if let Some(rest) = v.strip_prefix("data:image/") {
        let Some((kind, data)) = rest.split_once(";base64,") else { return false };
        return matches!(kind, "png" | "jpeg" | "gif" | "webp" | "avif")
            && data.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b' ' | b'\n' | b'\r'));
    }
    false
}

struct Walker {
    notes: Notes,
    sheets: Vec<String>,
}

impl Walker {
    fn children(&mut self, h: &Handle) -> Vec<Frag> {
        let mut out = Vec::new();
        for c in h.children.borrow().iter() {
            match &c.data {
                NodeData::Text { contents } => {
                    let t = contents.borrow().to_string();
                    if let Some(Frag::Text(prev)) = out.last_mut() {
                        prev.push_str(&t);
                    } else {
                        out.push(Frag::Text(t));
                    }
                }
                NodeData::Element { name, attrs, .. } => {
                    let attrs: Vec<(String, String)> = attrs
                        .borrow()
                        .iter()
                        .map(|a| {
                            let n = match &a.name.prefix {
                                Some(p) if !p.is_empty() => format!("{}:{}", &**p, &*a.name.local),
                                _ => a.name.local.to_string(),
                            };
                            (n, a.value.to_string())
                        })
                        .collect();
                    if let Some(f) = self.element(c, name, attrs) {
                        out.push(f);
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn element(&mut self, h: &Handle, name: &QualName, attrs: Vec<(String, String)>) -> Option<Frag> {
        let tag = qual_local(name);
        if is_svg_ns(name) {
            if tag == "svg" {
                let mut el = FragEl { tag: "svg".into(), source_tag: "svg".into(), ..FragEl::default() };
                self.meta_attrs(&mut el, &attrs);
                let mut svg = String::new();
                self.svg(h, &tag, &attrs, &mut svg, true);
                el.svg = Some(svg);
                return Some(Frag::El(Box::new(el)));
            }
            self.notes.svg.insert(format!("<{tag}> outside an <svg>"));
            return None;
        }
        if tag == "style" {
            self.sheets.push(text_of(h));
            return None;
        }
        if let Some(_why) = removed_reason(&tag) {
            self.notes.removed.insert(format!("<{tag}>"));
            return None;
        }
        let kept = HTML_TAGS.contains(&tag.as_str());
        let out_tag = if kept { tag.clone() } else { mapped_tag(&tag).to_owned() };
        if !kept {
            self.notes.replaced.insert(format!("<{tag}> → <{out_tag}>"));
        }
        let mut el = FragEl { tag: out_tag.clone(), source_tag: tag.clone(), ..FragEl::default() };
        for (k, v) in mapped_look(&tag) {
            css::set_decl(&mut el.inline_style, (*k).into(), (*v).into());
        }
        self.meta_attrs(&mut el, &attrs);
        for (n, v) in &attrs {
            let n = n.to_ascii_lowercase();
            match n.as_str() {
                "data-b-id" | "data-b-name" | "data-b-role" | "data-b-material" => {}
                "style" => {
                    let (decls, refused) = css::parse_style(v);
                    for (k, v) in decls {
                        css::set_decl(&mut el.inline_style, k, v);
                    }
                    self.notes.css.extend(refused);
                }
                "class" => el.classes.extend(v.split_whitespace().map(str::to_owned)),
                "src" if out_tag == "img" && img_src_ok(v.trim()) => el.attrs.push((n, v.trim().to_owned())),
                _ if plain_attr(&n) =>
                {
                    el.attrs.push((n, v.clone()))
                }
                _ => self.notes.attribute(&out_tag, &n),
            }
        }
        el.attrs.sort();
        el.attrs.dedup_by(|a, b| a.0 == b.0);
        if !VOID_TAGS.contains(&out_tag.as_str()) {
            el.children = self.children(h);
        }
        Some(Frag::El(Box::new(el)))
    }

    fn meta_attrs(&mut self, el: &mut FragEl, attrs: &[(String, String)]) {
        for (n, v) in attrs {
            match n.as_str() {
                "data-b-id" if crate::id::is_id(v.trim()) => el.bid = Some(v.trim().to_owned()),
                "data-b-name" if !v.trim().is_empty() => el.name = Some(v.trim().to_owned()),
                "data-b-role" if !v.trim().is_empty() => el.role = Some(v.trim().to_owned()),
                "data-b-material" => {
                    let (mat, bad) = material_attr(v);
                    el.mat = mat;
                    self.notes.material.extend(bad);
                }
                _ => {}
            }
        }
    }

    fn svg(&mut self, h: &Handle, tag: &str, attrs: &[(String, String)], out: &mut String, root: bool) {
        out.push('<');
        out.push_str(tag);
        let mut kept: Vec<(String, String)> = Vec::new();
        for (n, v) in attrs {
            let lower = n.to_ascii_lowercase();
            let bad = lower.starts_with("on")
                || lower == "href"
                || lower.starts_with("xlink:")
                || lower.starts_with("xmlns:")
                || lower.starts_with("data-b-")
                || (lower == "xmlns" && !root);
            if bad {
                if !lower.starts_with("xmlns") && !lower.starts_with("data-b-") {
                    self.notes.svg.insert(format!("{n} on <{tag}>"));
                }
                continue;
            }
            let v = if lower == "style" {
                let (decls, refused) = css::parse_style(v);
                self.notes.css.extend(refused);
                css::to_style_attr(&decls)
            } else {
                v.clone()
            };
            let lv = v.to_ascii_lowercase();
            if (lv.contains("url(") && !lv.replace(' ', "").contains("url(#")) || lv.contains("javascript:") {
                self.notes.svg.insert(format!("{n} on <{tag}> (it points outside the SVG)"));
                continue;
            }
            kept.push((n.clone(), v));
        }
        kept.sort();
        for (n, v) in &kept {
            out.push(' ');
            out.push_str(n);
            out.push_str("=\"");
            out.push_str(&crate::html::escape_attr(v));
            out.push('"');
        }
        out.push('>');
        let text_ok = matches!(tag, "title" | "desc" | "text" | "tspan");
        for c in h.children.borrow().iter() {
            match &c.data {
                NodeData::Text { contents } if text_ok => out.push_str(&crate::html::escape_text(&contents.borrow())),
                NodeData::Element { name, attrs, .. } => {
                    let t = qual_local(name);
                    if !is_svg_ns(name) {
                        self.notes.svg.insert(format!("<{t}> (HTML inside an SVG)"));
                        continue;
                    }
                    if let Some(why) = svg_reason(&t) {
                        self.notes.svg.insert(format!("<{t}>: {why}"));
                        continue;
                    }
                    if svg_silent(&t) {
                        continue;
                    }
                    if !SVG_TAGS.contains(&t.as_str()) {
                        self.notes.svg.insert(format!("<{t}>: not supported"));
                        continue;
                    }
                    let a: Vec<(String, String)> = attrs
                        .borrow()
                        .iter()
                        .map(|a| {
                            let n = match &a.name.prefix {
                                Some(p) if !p.is_empty() => format!("{}:{}", &**p, &*a.name.local),
                                _ => a.name.local.to_string(),
                            };
                            (n, a.value.to_string())
                        })
                        .collect();
                    self.svg(c, &t, &a, out, false);
                }
                _ => {}
            }
        }
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
    }
}

// ---------- stylesheet inlining ----------

#[derive(Debug, Clone, PartialEq)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, Option<String>)>,
}

#[derive(Debug, Clone, PartialEq)]
enum Comb {
    Descendant,
    Child,
}

#[derive(Debug, Clone)]
struct Selector {
    /// Rightmost compound last.
    parts: Vec<(Comb, Compound)>,
    spec: u32,
}

fn parse_compound(s: &str) -> Option<Compound> {
    let mut c = Compound { tag: None, id: None, classes: vec![], attrs: vec![] };
    let b = s.as_bytes();
    let mut i = 0;
    let ident = |i: &mut usize| {
        let st = *i;
        while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'-' || b[*i] == b'_') {
            *i += 1;
        }
        s[st..*i].to_owned()
    };
    if i < b.len() && b[i] == b'*' {
        i += 1;
    } else if i < b.len() && b[i].is_ascii_alphabetic() {
        c.tag = Some(ident(&mut i).to_ascii_lowercase());
    }
    while i < b.len() {
        match b[i] {
            b'.' => {
                i += 1;
                let n = ident(&mut i);
                if n.is_empty() {
                    return None;
                }
                c.classes.push(n);
            }
            b'#' => {
                i += 1;
                let n = ident(&mut i);
                if n.is_empty() {
                    return None;
                }
                c.id = Some(n);
            }
            b'[' => {
                let end = s[i..].find(']')? + i;
                let inner = &s[i + 1..end];
                match inner.split_once('=') {
                    Some((k, v)) => c.attrs.push((
                        k.trim().to_ascii_lowercase(),
                        Some(v.trim().trim_matches(['"', '\'']).to_owned()),
                    )),
                    None => c.attrs.push((inner.trim().to_ascii_lowercase(), None)),
                }
                i = end + 1;
            }
            _ => return None,
        }
    }
    Some(c)
}

fn parse_selector(s: &str) -> Option<Selector> {
    let spaced = s.replace('>', " > ");
    let mut parts = Vec::new();
    let mut comb = Comb::Descendant;
    for tok in spaced.split_whitespace() {
        if tok == ">" {
            comb = Comb::Child;
            continue;
        }
        parts.push((comb.clone(), parse_compound(tok)?));
        comb = Comb::Descendant;
    }
    if parts.is_empty() {
        return None;
    }
    let spec = parts.iter().fold(0, |acc, (_, c)| {
        acc + c.id.is_some() as u32 * 10_000
            + (c.classes.len() + c.attrs.len()) as u32 * 100
            + c.tag.is_some() as u32
    });
    Some(Selector { parts, spec })
}

struct Ctx<'a> {
    tag: &'a str,
    classes: &'a [String],
    attrs: &'a [(String, String)],
}

fn matches_compound(c: &Compound, e: &Ctx) -> bool {
    c.tag.as_deref().is_none_or(|t| t == e.tag)
        && c.id.as_deref().is_none_or(|id| e.attrs.iter().any(|(k, v)| k == "id" && v == id))
        && c.classes.iter().all(|cl| e.classes.contains(cl))
        && c.attrs.iter().all(|(k, v)| {
            if k == "class" {
                return v.as_ref().is_none_or(|v| e.classes.join(" ") == *v);
            }
            e.attrs.iter().any(|(ak, av)| ak == k && v.as_ref().is_none_or(|v| v == av))
        })
}

fn matches(sel: &Selector, el: &Ctx, ancestors: &[Ctx]) -> bool {
    let (_, last) = sel.parts.last().expect("non-empty");
    if !matches_compound(last, el) {
        return false;
    }
    // Walk the remaining compounds right to left against the ancestors (nearest last).
    fn rest(parts: &[(Comb, Compound)], comb: &Comb, anc: &[Ctx]) -> bool {
        let Some((c_comb, c)) = parts.last() else { return true };
        match comb {
            Comb::Child => {
                let Some((p, up)) = anc.split_last() else { return false };
                matches_compound(c, p) && rest(&parts[..parts.len() - 1], c_comb, up)
            }
            Comb::Descendant => (0..anc.len()).rev().any(|i| {
                matches_compound(c, &anc[i]) && rest(&parts[..parts.len() - 1], c_comb, &anc[..i])
            }),
        }
    }
    let n = sel.parts.len();
    rest(&sel.parts[..n - 1], &sel.parts[n - 1].0, ancestors)
}

struct Rule {
    sel: Selector,
    order: u32,
    decls: Vec<(String, String)>,
}

fn collect_rules(sheets: &[String], notes: &mut Notes) -> Vec<Rule> {
    use lightningcss::rules::CssRule;
    use lightningcss::stylesheet::{ParserOptions, PrinterOptions, StyleSheet};
    use lightningcss::traits::ToCss;
    let mut rules = Vec::new();
    let mut order = 0;
    for text in sheets {
        let Ok(sheet) = StyleSheet::parse(text, ParserOptions::default()) else {
            notes.rules.insert("a <style> block that does not parse".into());
            continue;
        };
        for rule in &sheet.rules.0 {
            match rule {
                CssRule::Style(r) => {
                    let sel_text = r.selectors.to_css_string(PrinterOptions::default()).unwrap_or_default();
                    let mut decls = Vec::new();
                    for p in r.declarations.declarations.iter().chain(r.declarations.important_declarations.iter()) {
                        let name = p.property_id().name().to_owned();
                        let Ok(value) = p.value_to_css_string(PrinterOptions::default()) else { continue };
                        match css::validate(&name, &value) {
                            Ok((n, v)) => css::set_decl(&mut decls, n, v),
                            Err(e) => {
                                notes.css.insert(e.describe(&name, &value));
                            }
                        }
                    }
                    for one in sel_text.split(',') {
                        match parse_selector(one.trim()) {
                            Some(sel) => {
                                rules.push(Rule { sel, order, decls: decls.clone() });
                                order += 1;
                            }
                            None => {
                                notes.rules.insert(one.trim().to_owned());
                            }
                        }
                    }
                }
                CssRule::Media(_) => {
                    notes.rules.insert("@media (frames are a fixed size; set styles directly)".into());
                }
                // Kept as project motions by Project::apply_ops (D-160).
                CssRule::Keyframes(_) => {}
                CssRule::FontFace(_) => {
                    notes.rules.insert("@font-face (upload fonts to the project instead)".into());
                }
                CssRule::Import(_) => {
                    notes.rules.insert("@import (nothing loads from outside)".into());
                }
                _ => {
                    notes.rules.insert("an at-rule".into());
                }
            }
        }
    }
    rules
}

/// An ancestor's tag, classes and attributes, for selector matching.
type Ancestor = (String, Vec<String>, Vec<(String, String)>);

fn apply_rules(items: &mut [Frag], rules: &[Rule], anc: &mut Vec<Ancestor>) {
    for item in items.iter_mut() {
        let Frag::El(el) = item else { continue };
        {
            let ctx = Ctx { tag: &el.source_tag, classes: &el.classes, attrs: &el.attrs };
            let ancestors: Vec<Ctx> =
                anc.iter().map(|(t, c, a)| Ctx { tag: t, classes: c, attrs: a }).collect();
            for r in rules {
                if matches(&r.sel, &ctx, &ancestors) {
                    for (k, v) in &r.decls {
                        el.sheet_style.push((r.sel.spec, r.order, k.clone(), v.clone()));
                    }
                }
            }
        }
        anc.push((el.source_tag.clone(), el.classes.clone(), el.attrs.clone()));
        apply_rules(&mut el.children, rules, anc);
        anc.pop();
    }
}

/// Merges stylesheet rules, compiled classes and the style attribute, in rising precedence.
fn finish(items: &mut [Frag], notes: &mut Notes) {
    for item in items.iter_mut() {
        let Frag::El(el) = item else { continue };
        let mut style: Vec<(String, String)> = Vec::new();
        el.sheet_style.sort_by_key(|a| (a.0, a.1));
        for (_, _, k, v) in el.sheet_style.drain(..) {
            css::set_decl(&mut style, k, v);
        }
        let classes: Vec<&str> = el.classes.iter().map(String::as_str).collect();
        let compiled = crate::tailwind::compile(&classes);
        for (k, v) in compiled.decls {
            match css::validate(&k, &v) {
                Ok((k, v)) => css::set_decl(&mut style, k, v),
                Err(e) => {
                    notes.css.insert(e.describe(&k, &v));
                }
            }
        }
        // Classes that only served a <style> rule are not reported as unknown.
        notes.classes.extend(compiled.unknown);
        notes.variants.extend(compiled.variants);
        for (k, v) in el.inline_style.drain(..) {
            css::set_decl(&mut style, k, v);
        }
        el.style = style;
        finish(&mut el.children, notes);
    }
}

fn class_names_used(rules: &[Rule]) -> BTreeSet<String> {
    rules.iter().flat_map(|r| r.sel.parts.iter().flat_map(|(_, c)| c.classes.iter().cloned())).collect()
}

/// Parses, sanitizes and inlines a fragment.
pub fn parse(html: &str) -> Parsed {
    let dom = parse_fragment(
        RcDom::default(),
        ParseOpts::default(),
        QualName::new(None, ns!(html), local_name!("body")),
        vec![],
        false,
    )
    .one(html);
    let mut w = Walker { notes: Notes::default(), sheets: Vec::new() };
    let doc = dom.document;
    let root = doc.children.borrow().first().cloned();
    let mut roots = match root {
        Some(html_el) => w.children(&html_el),
        None => Vec::new(),
    };
    let rules = collect_rules(&w.sheets, &mut w.notes);
    if !rules.is_empty() {
        apply_rules(&mut roots, &rules, &mut Vec::new());
    }
    let mut notes = std::mem::take(&mut w.notes);
    finish(&mut roots, &mut notes);
    let used = class_names_used(&rules);
    notes.classes.retain(|c| !used.contains(c));
    Parsed { roots, dropped: notes.lines() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(f: &Frag) -> &FragEl {
        match f {
            Frag::El(e) => e,
            Frag::Text(t) => panic!("text {t:?}"),
        }
    }

    #[test]
    fn keeps_svg_data_images() {
        let p = parse(r#"<img src="data:image/svg+xml;base64,PHN2Zy8+" alt=""><img src="data:image/svg+xml,%3Csvg%2F%3E" alt=""><img src="data:image/svg+xml;base64," alt="">"#);
        let srcs: Vec<bool> = p.roots.iter().map(|r| el(r).attrs.iter().any(|(k, _)| k == "src")).collect();
        assert_eq!(srcs, vec![true, true, false]);
    }

    #[test]
    fn reads_a_material_from_html() {
        let p = parse(r#"<div data-b-material="shader: warp; colors: #0b0913, #2a1e47; speed: 12; wobble: 3"></div>"#);
        let e = el(&p.roots[0]);
        assert_eq!(
            e.mat,
            vec![
                ("colors".to_owned(), "#0b0913, #2a1e47".to_owned()),
                ("kind".to_owned(), "shader".to_owned()),
                ("shader".to_owned(), "warp".to_owned()),
                ("speed".to_owned(), "12".to_owned()),
            ]
        );
        assert!(p.dropped.iter().any(|d| d.contains("wobble")), "{:?}", p.dropped);
        assert!(!e.attrs.iter().any(|(k, _)| k == "data-b-material"));
    }

    #[test]
    fn strips_scripts_handlers_and_sources() {
        let p = parse(
            r#"<div onclick="x()" class="p-4"><script>alert(1)</script><img src="https://x.test/a.png" alt="A"><a href="https://x.test">Go</a><iframe src="x"></iframe></div>"#,
        );
        assert_eq!(p.roots.len(), 1);
        let d = el(&p.roots[0]);
        assert_eq!(d.style, vec![("padding".into(), "1rem".into())]);
        assert!(d.attrs.is_empty());
        assert_eq!(d.children.len(), 2);
        assert_eq!(el(&d.children[0]).attrs, vec![("alt".into(), "A".into())]);
        let all = p.dropped.join("\n");
        assert!(all.contains("<script>"), "{all}");
        assert!(all.contains("<iframe>"));
        assert!(all.contains("onclick on <div>"));
        assert!(all.contains("src on <img>"));
        assert!(all.contains("href on <a>"));
    }

    #[test]
    fn maps_unknown_tags_and_keeps_content() {
        let p = parse("<custom-card><kbd>K</kbd></custom-card>");
        let d = el(&p.roots[0]);
        assert_eq!(d.tag, "div");
        let k = el(&d.children[0]);
        assert_eq!(k.tag, "span");
        assert_eq!(k.style, vec![("font-family".into(), "monospace".into())]);
        assert!(p.dropped[0].starts_with("Replaced tags"));
    }

    #[test]
    fn inlines_style_rules_by_specificity() {
        let p = parse(
            "<style>.card{padding:8px;color:red} #hero{color:blue} section > .card p{margin:0}</style>\
             <section><div class=\"card\" id=\"hero\" style=\"padding:2px\"><p>x</p></div></section>",
        );
        let s = el(&p.roots[0]);
        let card = el(&s.children[0]);
        assert_eq!(card.style, vec![("padding".into(), "2px".into()), ("color".into(), "#00f".into())]);
        assert_eq!(el(&card.children[0]).style, vec![("margin".into(), "0".into())]);
        assert!(p.dropped.is_empty(), "{:?}", p.dropped);
    }

    #[test]
    fn reports_unsupported_rules() {
        let p = parse("<style>a:hover{color:red} @media (min-width:1px){div{color:red}}</style><div></div>");
        let all = p.dropped.join("\n");
        assert!(all.contains("a:hover"), "{all}");
        assert!(all.contains("@media"));
    }

    #[test]
    fn sanitizes_svg() {
        let p = parse(
            r##"<svg viewBox="0 0 10 10" onload="x()"><script>1</script><path d="M0 0L10 10" fill="url(https://x)"/><circle r="2" fill="url(#g)"/></svg>"##,
        );
        let s = el(&p.roots[0]);
        let svg = s.svg.as_deref().unwrap();
        assert!(svg.starts_with("<svg viewBox=\"0 0 10 10\">"), "{svg}");
        assert!(!svg.contains("script"));
        assert!(svg.contains("<path d=\"M0 0L10 10\"></path>"));
        assert!(svg.contains("fill=\"url(#g)\""));
        assert!(p.dropped.join(" ").contains("SVG"));
    }

    #[test]
    fn keeps_valid_incoming_ids_and_names() {
        let p = parse(r#"<div data-b-id="aB3dE5gH" data-b-name="Hero" data-b-role="card"></div><div data-b-id="bad"></div>"#);
        let a = el(&p.roots[0]);
        assert_eq!(a.bid.as_deref(), Some("aB3dE5gH"));
        assert_eq!(a.name.as_deref(), Some("Hero"));
        assert_eq!(a.role.as_deref(), Some("card"));
        assert_eq!(el(&p.roots[1]).bid, None);
    }
}
