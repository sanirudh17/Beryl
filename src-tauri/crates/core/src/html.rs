// SPDX-License-Identifier: AGPL-3.0-only
//! HTML is a projection of the node map (ARCHITECTURE §2.3, D-004).
//! - `build` turns a sanitized fragment into node trees: an element whose content is only inline
//!   text becomes a text node (its inline tags become marks on YText runs); other elements keep
//!   their children as nodes, and loose text between them becomes an anonymous `#text` run.
//! - `serialize` writes nodes back out deterministically: `data-b-id` first, attributes sorted,
//!   `style` last in declaration order, marks nested in a fixed order. Unchanged nodes therefore
//!   always produce the same bytes.

use crate::model::{Kind, NodeData, Run, TEXT_RUN_TAG, normalize_runs};
use crate::sanitize::{Frag, FragEl, VOID_TAGS};
use std::collections::{BTreeMap, BTreeSet};

/// Inline marks in their canonical nesting order (outermost first).
pub const MARK_ORDER: &[&str] = &["a", "strong", "b", "em", "i", "u", "s", "mark", "small", "sub", "sup", "code", "span"];

pub fn escape_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '\u{a0}' => o.push_str("&nbsp;"),
            _ => o.push(c),
        }
    }
    o
}

pub fn escape_attr(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '"' => o.push_str("&quot;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            _ => o.push(c),
        }
    }
    o
}

/// A node with its children, before it has a parent or an order.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeTree {
    pub data: NodeData,
    pub children: Vec<NodeTree>,
}

impl NodeTree {
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(NodeTree::count).sum::<usize>()
    }

    pub fn ids(&self, out: &mut Vec<String>) {
        out.push(self.data.id.clone());
        for c in &self.children {
            c.ids(out);
        }
    }
}

fn is_blank(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_whitespace())
}

/// Collapses runs of ASCII whitespace to one space (non-breaking spaces stay).
fn collapse(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut ws = false;
    for c in s.chars() {
        if c.is_ascii_whitespace() {
            if !ws {
                o.push(' ');
            }
            ws = true;
        } else {
            o.push(c);
            ws = false;
        }
    }
    o
}

fn inline_only(children: &[Frag]) -> bool {
    children.iter().all(|c| match c {
        Frag::Text(_) => true,
        // An inline tag that carries a layer id is a layer the document already knows, not a mark.
        Frag::El(e) => {
            e.svg.is_none()
                && e.bid.is_none()
                && !drawn_box(e)
                && (e.tag == "br" || (MARK_ORDER.contains(&e.tag.as_str()) && inline_only(&e.children)))
        }
    })
}

/// An empty inline element that draws something (a status dot, a swatch, a divider): it has a
/// size, a background or a border of its own. Text can't hold it as a mark, so it stays a layer
/// instead of vanishing.
fn drawn_box(e: &FragEl) -> bool {
    !has_content(&e.children)
        && e.tag != "br"
        && e.style.iter().any(|(k, v)| {
            let v = v.trim();
            matches!(k.as_str(), "width" | "height" | "min-width" | "min-height" | "inline-size" | "block-size" | "aspect-ratio")
                || ((k.starts_with("background") || k.starts_with("border") || k == "box-shadow" || k == "outline") && v != "none" && v != "0" && !v.is_empty())
        })
}

/// A flex or grid container whose children are inline elements with nothing but white space
/// between them: each child is an item of the layout (its gap and alignment apply), so each
/// stays a layer instead of merging into one run of text.
fn separate_items(e: &FragEl) -> bool {
    let lays_out = e.style.iter().any(|(k, v)| {
        k == "display" && matches!(v.trim(), "flex" | "inline-flex" | "grid" | "inline-grid")
    });
    let items = e.children.iter().filter(|c| matches!(c, Frag::El(el) if el.tag != "br")).count();
    let prose = e.children.iter().any(|c| matches!(c, Frag::Text(t) if !is_blank(t)));
    lays_out && items >= 2 && !prose
}

/// Whether white space inside `e` is kept as written: `<pre>` and `<textarea>`, an element whose
/// own `white-space` keeps it (`pre`, `pre-wrap`, `break-spaces`), or one inside such an element
/// unless its own `white-space` collapses again. Code previews set `white-space: pre` on a span.
fn keeps_spaces(e: &FragEl, pre_in: bool) -> bool {
    let own = e.style.iter().rev().find(|(k, _)| k == "white-space" || k == "white-space-collapse").map(|(k, v)| (k.as_str(), v.trim()));
    match own {
        Some(("white-space", v)) => matches!(v, "pre" | "pre-wrap" | "break-spaces"),
        Some((_, v)) => matches!(v, "preserve" | "preserve-spaces" | "break-spaces"),
        None => pre_in || matches!(e.tag.as_str(), "pre" | "textarea"),
    }
}

fn has_content(children: &[Frag]) -> bool {
    children.iter().any(|c| match c {
        Frag::Text(t) => !is_blank(t),
        Frag::El(e) => e.tag == "br" || has_content(&e.children),
    })
}

struct Builder<'a> {
    ids: &'a mut dyn FnMut(Option<&str>) -> String,
    inline_attrs: BTreeSet<String>,
}

impl Builder<'_> {
    fn runs(&mut self, children: &[Frag], marks: &BTreeMap<String, String>, out: &mut Vec<Run>) {
        for c in children {
            match c {
                Frag::Text(t) => out.push(Run { text: t.clone(), br: false, marks: marks.clone() }),
                Frag::El(e) if e.tag == "br" => out.push(Run { text: String::new(), br: true, marks: marks.clone() }),
                Frag::El(e) => {
                    let mut m = marks.clone();
                    let own = crate::css::to_style_attr(&e.style);
                    if e.tag == "span" {
                        m.insert("span".into(), own);
                    } else {
                        m.insert(e.tag.clone(), String::new());
                        // `<b style="color: …">`: the mark stays, its style joins the run's span
                        // style (after any it is inside, so the inner one wins as in the browser).
                        if !own.is_empty() {
                            let outer = m.get("span").cloned().unwrap_or_default();
                            let joined = if outer.trim().is_empty() { own } else { format!("{}; {own}", outer.trim_end().trim_end_matches(';')) };
                            m.insert("span".into(), joined);
                        }
                    }
                    for (k, _) in &e.attrs {
                        self.inline_attrs.insert(format!("{k} on <{}>", e.tag));
                    }
                    self.runs(&e.children, &m, out);
                }
            }
        }
    }

    fn text_runs(&mut self, children: &[Frag], pre: bool) -> Vec<Run> {
        let mut runs = Vec::new();
        self.runs(children, &BTreeMap::new(), &mut runs);
        if !pre {
            let mut prev_space = true;
            for r in runs.iter_mut() {
                if r.br {
                    prev_space = true;
                    continue;
                }
                let mut t = collapse(&r.text);
                if prev_space {
                    t = t.trim_start_matches(' ').to_owned();
                }
                if !t.is_empty() {
                    prev_space = t.ends_with(' ');
                }
                r.text = t;
            }
            if let Some(last) = runs.iter_mut().rev().find(|r| !r.br && !r.text.is_empty()) {
                let t = last.text.trim_end_matches(' ').to_owned();
                last.text = t;
            }
        }
        normalize_runs(runs)
    }

    fn node(&mut self, e: &FragEl, pre_in: bool) -> NodeTree {
        let id = (self.ids)(e.bid.as_deref());
        let mut d = NodeData::new(id, Kind::El, e.tag.clone());
        d.attrs = e.attrs.clone();
        d.style = e.style.clone();
        d.name = e.name.clone();
        d.role = e.role.clone();
        d.mat = e.mat.clone();
        if let Some(svg) = &e.svg {
            d.kind = Kind::Svg;
            d.svg = Some(svg.clone());
            return NodeTree { data: d, children: vec![] };
        }
        if VOID_TAGS.contains(&e.tag.as_str()) {
            return NodeTree { data: d, children: vec![] };
        }
        let pre = keeps_spaces(e, pre_in);
        if !e.children.is_empty() && inline_only(&e.children) && has_content(&e.children) && !separate_items(e) {
            d.kind = Kind::Text;
            d.text = self.text_runs(&e.children, pre);
            return NodeTree { data: d, children: vec![] };
        }
        let children = self.list(&e.children, pre);
        NodeTree { data: d, children }
    }

    fn list(&mut self, items: &[Frag], pre: bool) -> Vec<NodeTree> {
        let mut out = Vec::new();
        for f in items {
            match f {
                Frag::El(e) => out.push(self.node(e, pre)),
                Frag::Text(t) if !is_blank(t) => {
                    let text = if pre { t.clone() } else { collapse(t) };
                    let mut d = NodeData::new((self.ids)(None), Kind::Text, TEXT_RUN_TAG);
                    d.text = vec![Run::plain(text)];
                    out.push(NodeTree { data: d, children: vec![] });
                }
                Frag::Text(_) => {}
            }
        }
        out
    }
}

/// Builds node trees from a sanitized fragment. `ids` returns the id for each new node, given
/// the `data-b-id` the HTML carried (if any). Also returns `dropped` lines for inline tags that
/// lost attributes.
pub fn build(roots: &[Frag], ids: &mut dyn FnMut(Option<&str>) -> String) -> (Vec<NodeTree>, Vec<String>) {
    let mut b = Builder { ids, inline_attrs: BTreeSet::new() };
    let trees = b.list(roots, false);
    let mut dropped = Vec::new();
    if !b.inline_attrs.is_empty() {
        dropped.push(format!(
            "Dropped attributes on inline text tags (text runs keep only their formatting): {}",
            b.inline_attrs.iter().take(10).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    (trees, dropped)
}

/// Read access the serializer needs.
pub trait Source {
    fn node(&self, id: &str) -> Option<NodeData>;
    /// Child ids in order.
    fn children(&self, id: &str) -> Vec<String>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SerializeOpts {
    /// Write `data-b-name` / `data-b-role` / `data-b-hidden` (for agents and round trips).
    pub meta: bool,
}

pub fn write_runs(runs: &[Run], out: &mut String) {
    for r in runs {
        if r.br {
            out.push_str("<br>");
            continue;
        }
        let open: Vec<&str> = MARK_ORDER.iter().copied().filter(|m| r.marks.contains_key(*m)).collect();
        for m in &open {
            out.push('<');
            out.push_str(m);
            if *m == "span" {
                let v = &r.marks["span"];
                if !v.is_empty() {
                    out.push_str(" style=\"");
                    out.push_str(&escape_attr(v));
                    out.push('"');
                }
            }
            out.push('>');
        }
        out.push_str(&escape_text(&r.text));
        for m in open.iter().rev() {
            out.push_str("</");
            out.push_str(m);
            out.push('>');
        }
    }
}

fn open_tag(n: &NodeData, tag: &str, opts: SerializeOpts, extra: &str, out: &mut String) {
    out.push('<');
    out.push_str(tag);
    out.push_str(" data-b-id=\"");
    out.push_str(&n.id);
    out.push('"');
    out.push_str(extra);
    if opts.meta {
        if let Some(v) = &n.name {
            out.push_str(&format!(" data-b-name=\"{}\"", escape_attr(v)));
        }
        if let Some(v) = &n.role {
            out.push_str(&format!(" data-b-role=\"{}\"", escape_attr(v)));
        }
        if n.hidden {
            out.push_str(" data-b-hidden=\"\"");
        }
        // The layer's material, in the form create_frame and write_html read back (custom GLSL,
        // which may hold semicolons, is not carried).
        let mat: Vec<String> = n.mat.iter().filter(|(k, _)| k != "glsl").map(|(k, v)| format!("{k}: {v}")).collect();
        if !mat.is_empty() {
            out.push_str(&format!(" data-b-material=\"{}\"", escape_attr(&mat.join("; "))));
        }
        // Design-system links agents can read (D-156); incoming `data-b-*` is dropped, so these
        // never round-trip into attributes.
        for (k, v) in &n.link {
            if matches!(k.as_str(), "screen" | "taste" | "component" | "slot" | "go" | "go-anim" | "go-ms" | "approval" | "mirrors" | "device" | "screen-state" | "version") || k.starts_with("bp-") {
                out.push_str(&format!(" data-b-{k}=\"{}\"", escape_attr(v)));
            }
        }
    }
    // Instances in every output (D-158): states are CSS on these, behaviours work from them.
    let mut behaviour = None;
    let mut state = None;
    for (k, v) in &n.link {
        match k.as_str() {
            "instance" | "src" => out.push_str(&format!(" data-b-{k}=\"{}\"", escape_attr(v))),
            "state" => {
                state = Some(v.as_str());
                out.push_str(&format!(" data-b-state=\"{}\"", escape_attr(v)));
            }
            "behaviour" => {
                behaviour = Some(v.as_str());
                out.push_str(&format!(" data-b-behaviour=\"{}\"", escape_attr(v)));
            }
            _ => {}
        }
    }
    if let Some(b) = behaviour {
        let has = |a: &str| n.attrs.iter().any(|(k, _)| k == a);
        if let Some(role) = crate::components::Behaviour::role(b)
            && !has("role")
        {
            out.push_str(&format!(" role=\"{role}\""));
        }
        if !has("tabindex") && b != "textfield" {
            out.push_str(" tabindex=\"0\"");
        }
        if matches!(b, "switch" | "checkbox") && !has("aria-checked") {
            out.push_str(&format!(" aria-checked=\"{}\"", state == Some("checked")));
        }
    }
    // A dark frame switches the tokens' values (`[data-b-theme="dark"]`), in every output.
    if let Some((_, v)) = n.link.iter().find(|(k, _)| k == "theme") {
        out.push_str(&format!(" data-b-theme=\"{}\"", escape_attr(v)));
    }
    for (k, v) in &n.attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        out.push_str(&escape_attr(v));
        out.push('"');
    }
    if !n.style.is_empty() {
        out.push_str(" style=\"");
        out.push_str(&escape_attr(&crate::css::to_style_attr(&n.style)));
        out.push('"');
    }
    out.push('>');
}

/// Serializes one node and its subtree.
pub fn serialize(src: &dyn Source, id: &str, opts: SerializeOpts, out: &mut String) {
    let Some(n) = src.node(id) else { return };
    match n.kind {
        Kind::Text if n.tag == TEXT_RUN_TAG => write_runs(&n.text, out),
        Kind::Text => {
            open_tag(&n, &n.tag, opts, "", out);
            write_runs(&n.text, out);
            out.push_str(&format!("</{}>", n.tag));
        }
        Kind::Svg => {
            let svg = n.svg.as_deref().unwrap_or("<svg></svg>");
            let rest = svg.strip_prefix("<svg").unwrap_or(svg);
            out.push_str(&format!("<svg data-b-id=\"{}\"", n.id));
            if opts.meta
                && let Some(v) = &n.name
            {
                out.push_str(&format!(" data-b-name=\"{}\"", escape_attr(v)));
            }
            out.push_str(rest);
        }
        Kind::Frame => {
            open_tag(&n, "div", opts, " data-b-frame=\"\"", out);
            for c in src.children(id) {
                serialize(src, &c, opts, out);
            }
            out.push_str("</div>");
        }
        Kind::El | Kind::Instance => {
            open_tag(&n, &n.tag, opts, "", out);
            if VOID_TAGS.contains(&n.tag.as_str()) {
                return;
            }
            for c in src.children(id) {
                serialize(src, &c, opts, out);
            }
            out.push_str(&format!("</{}>", n.tag));
        }
    }
}

pub fn to_html(src: &dyn Source, id: &str, opts: SerializeOpts) -> String {
    let mut s = String::new();
    serialize(src, id, opts, &mut s);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Mem {
        nodes: HashMap<String, NodeData>,
        kids: HashMap<String, Vec<String>>,
    }

    impl Source for Mem {
        fn node(&self, id: &str) -> Option<NodeData> {
            self.nodes.get(id).cloned()
        }
        fn children(&self, id: &str) -> Vec<String> {
            self.kids.get(id).cloned().unwrap_or_default()
        }
    }

    fn load(trees: &[NodeTree], parent: &str, m: &mut Mem) {
        for t in trees {
            m.kids.entry(parent.into()).or_default().push(t.data.id.clone());
            m.nodes.insert(t.data.id.clone(), t.data.clone());
            load(&t.children, &t.data.id, m);
        }
    }

    fn html_of(src: &str) -> (String, Vec<String>) {
        let p = crate::sanitize::parse(src);
        let mut n = 0;
        let mut ids = |given: Option<&str>| {
            given.map(str::to_owned).unwrap_or_else(|| {
                n += 1;
                format!("n{n:07}")
            })
        };
        let (trees, mut dropped) = build(&p.roots, &mut ids);
        dropped.extend(p.dropped);
        let mut m = Mem { nodes: HashMap::new(), kids: HashMap::new() };
        load(&trees, "", &mut m);
        let roots = m.kids.get("").cloned().unwrap_or_default();
        let mut s = String::new();
        for r in roots {
            serialize(&m, &r, SerializeOpts { meta: true }, &mut s);
        }
        (s, dropped)
    }

    #[test]
    fn text_elements_become_runs() {
        let (h, _) = html_of("<p>\n  Hello <strong>bold <em>both</em></strong> and<br>next  line\n</p>");
        assert_eq!(
            h,
            "<p data-b-id=\"n0000001\">Hello <strong>bold </strong><strong><em>both</em></strong> and<br>next line</p>"
        );
    }

    #[test]
    fn blocks_keep_children_and_loose_text() {
        let (h, _) = html_of("<div class=\"flex gap-2\">\n  <h1>Title</h1>\n  Loose <img alt=\"x\">\n</div>");
        assert_eq!(
            h,
            "<div data-b-id=\"n0000001\" style=\"display: flex; gap: 0.5rem\"><h1 data-b-id=\"n0000002\">Title</h1> Loose <img data-b-id=\"n0000004\" alt=\"x\"></div>"
        );
    }

    #[test]
    fn flex_items_stay_layers() {
        let (h, _) = html_of("<div style=\"display:flex;gap:24px\"><span>Components</span><span>Docs</span></div>");
        assert_eq!(
            h,
            "<div data-b-id=\"n0000001\" style=\"display: flex; gap: 24px\"><span data-b-id=\"n0000002\">Components</span><span data-b-id=\"n0000003\">Docs</span></div>"
        );
        // Prose in a flex box stays rich text.
        let (p, _) = html_of("<p style=\"display:flex\">Hello <b>world</b></p>");
        assert!(p.contains("Hello <b>world</b>"), "{p}");
    }

    #[test]
    fn svg_namespace_keeps_its_name() {
        let (h, _) = html_of("<div><svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 4\"><rect width=\"4\" height=\"4\"/></svg></div>");
        assert!(!h.contains(":xmlns"), "{h}");
    }

    #[test]
    fn white_space_pre_keeps_spaces() {
        // A code line: highlighted tokens in a span that keeps its spaces.
        let (h, _) = html_of("<span style=\"white-space:pre\">    <b>let</b>  x = <i>1</i>;</span>");
        assert!(h.contains(">    <b>let</b>  x = <i>1</i>;</span>"), "{h}");
        // Inherited by a child, and undone by a child that collapses again.
        let (h, _) = html_of("<div style=\"white-space:pre-wrap\"><p>a   b</p><p style=\"white-space:normal\">c   d</p></div>");
        assert!(h.contains(">a   b</p>") && h.contains(">c d</p>"), "{h}");
        // Ordinary text still collapses.
        let (h, _) = html_of("<p>a   b</p>");
        assert!(h.contains(">a b</p>"), "{h}");
    }

    #[test]
    fn serialization_is_a_fixed_point() {
        let src = r#"<section data-b-name="Hero" class="p-6 bg-white"><h2 style="color: red">A <span style="color: blue">b</span></h2><ul><li>One</li><li>Two</li></ul><svg viewBox="0 0 4 4"><rect width="4" height="4"></rect></svg><p></p></section>"#;
        let (a, _) = html_of(src);
        let (b, _) = html_of(&a);
        assert_eq!(a, b);
    }

    #[test]
    fn a_styled_inline_tag_keeps_its_style() {
        let (h, dropped) = html_of(r#"<p>a <b style="color: #ff0000">b</b> <span style="font-size: 20px"><em style="color: #00ff00">c</em></span></p>"#);
        assert!(dropped.is_empty(), "{dropped:?}");
        // The bold run is still bold and red; the italic run keeps its size and its own colour.
        assert!(h.contains("color: #ff0000") && h.contains("<b>") && h.contains(">b<"), "{h}");
        assert!(h.contains("font-size: 20px; color: #00ff00") && h.contains("<em>"), "{h}");
    }

    #[test]
    fn inline_attributes_are_reported() {
        let (_, dropped) = html_of(r#"<p>a <strong id="x">b</strong></p>"#);
        assert!(dropped.iter().any(|d| d.contains("id on <strong>")), "{dropped:?}");
    }
}
