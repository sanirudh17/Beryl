// SPDX-License-Identifier: AGPL-3.0-only
//! Copy as code (step 12, D-168): a layer as clean HTML, as JSX, or as JSX with Tailwind v4
//! classes. Works from the layer's serialized HTML, so text runs, SVG and images come along.
//! Beryl's own `data-b-*` markers are removed; every declaration without a clean class stays
//! inline, so the output always renders the same as the canvas.
//!
//! The style-to-class mapping is ported from Straye's `packages/doc/src/tailwind.ts`
//! (AGPL-3.0, credited in NOTICE), rewritten for kebab-case declarations, with margins added.

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, QualName, local_name, ns, parse_fragment};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Html,
    Jsx,
    Tailwind,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        match s.to_ascii_lowercase().as_str() {
            "html" => Some(Format::Html),
            "jsx" | "react" => Some(Format::Jsx),
            "tailwind" | "jsx-tailwind" | "tailwind-jsx" => Some(Format::Tailwind),
            _ => None,
        }
    }
}

/// One element of the parsed layer.
#[derive(Debug, Clone)]
enum El {
    Tag { tag: String, attrs: Vec<(String, String)>, children: Vec<El> },
    Text(String),
}

const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];
const INLINE: &[&str] = &["a", "b", "strong", "i", "em", "span", "code", "small", "sub", "sup", "u", "s", "mark", "br", "kbd", "abbr"];

fn parse(html: &str) -> Vec<El> {
    let dom = parse_fragment(RcDom::default(), ParseOpts::default(), QualName::new(None, ns!(html), local_name!("body")), vec![], false).one(html);
    let root = dom.document.children.borrow().first().cloned();
    root.map(|r| kids(&r)).unwrap_or_default()
}

fn kids(h: &Handle) -> Vec<El> {
    h.children.borrow().iter().filter_map(el).collect()
}

fn el(h: &Handle) -> Option<El> {
    match &h.data {
        NodeData::Element { name, attrs, .. } => {
            let attrs: Vec<(String, String)> = attrs
                .borrow()
                .iter()
                .map(|a| {
                    let n = match &a.name.prefix {
                        Some(p) => format!("{p}:{}", a.name.local),
                        None => a.name.local.to_string(),
                    };
                    (n, a.value.to_string())
                })
                .filter(|(n, _)| keep_attr(n))
                .collect();
            // <template> contents live in a separate fragment; nothing in a layer uses it.
            Some(El::Tag { tag: name.local.to_string(), attrs, children: kids(h) })
        }
        NodeData::Text { contents } => Some(El::Text(contents.borrow().to_string())),
        _ => None,
    }
}

/// Beryl's markers stay behind; a behaviour's state attributes are the app's to decide.
fn keep_attr(n: &str) -> bool {
    !n.starts_with("data-b-") && n != "contenteditable" && n != "spellcheck"
}

/// The layer `html` (as `Project::html` gives it, meta off) in `format`. `name` names the JSX
/// component (PascalCase; default `Layer`). `size` is a frame's box, which lives outside its
/// style on the canvas: the code root gets it unless its style already sizes it.
pub fn generate(html: &str, format: Format, name: Option<&str>, size: Option<(f64, f64)>) -> String {
    let mut roots = parse(html);
    for r in roots.iter_mut() {
        compact_tree(r);
    }
    // The top layer sat at a place on the canvas or in its parent; code starts it in flow.
    if let Some(El::Tag { attrs, .. }) = roots.first_mut()
        && let Some((_, style)) = attrs.iter_mut().find(|(n, _)| n == "style")
    {
        let decls: Vec<(String, String)> = split(style).into_iter().filter(|(k, _)| !matches!(k.as_str(), "left" | "top" | "translate")).collect();
        let pos_abs = decls.iter().any(|(k, v)| k == "position" && v == "absolute");
        *style = decls.into_iter().filter(|(k, _)| !(pos_abs && k == "position")).map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("; ");
    }
    if let (Some((w, h)), Some(El::Tag { attrs, .. })) = (size, roots.first_mut()) {
        if !attrs.iter().any(|(n, _)| n == "style") {
            attrs.push(("style".into(), String::new()));
        }
        if let Some((_, style)) = attrs.iter_mut().find(|(n, _)| n == "style") {
            let decls = split(style);
            let has = |k: &str| decls.iter().any(|(n, _)| n == k);
            let mut front: Vec<(String, String)> = Vec::new();
            if !has("position") {
                front.push(("position".into(), "relative".into()));
            }
            for (k, v) in [("width", w), ("height", h)] {
                if !has(k) {
                    front.push((k.to_owned(), format!("{}px", fmt_num(v))));
                }
            }
            *style = front.into_iter().chain(decls).map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("; ");
        }
    }
    let mut out = String::new();
    match format {
        Format::Html => {
            for r in &roots {
                html_of(r, 0, &mut out);
            }
        }
        Format::Jsx | Format::Tailwind => {
            let comp = pascal(name.unwrap_or("Layer"));
            out.push_str(&format!("export function {comp}() {{\n  return (\n"));
            let body: Vec<&El> = roots.iter().filter(|r| !matches!(r, El::Text(t) if t.trim().is_empty())).collect();
            let many = body.len() > 1;
            if many {
                out.push_str("    <>\n");
            }
            for r in body {
                jsx_of(r, if many { 3 } else { 2 }, format == Format::Tailwind, false, &mut out);
            }
            if many {
                out.push_str("    </>\n");
            }
            out.push_str("  )\n}\n");
        }
    }
    out
}

fn pascal(s: &str) -> String {
    let p: String = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect();
    if p.is_empty() || p.starts_with(|c: char| c.is_ascii_digit()) { format!("Layer{p}") } else { p }
}

fn ind(d: usize) -> String {
    "  ".repeat(d)
}

/// An element whose children are all text or inline elements prints on one line.
fn inline_only(children: &[El]) -> bool {
    children.iter().all(|c| match c {
        El::Text(_) => true,
        El::Tag { tag, children, .. } => INLINE.contains(&tag.as_str()) && inline_only(children),
    })
}

fn esc_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;")
}

fn html_of(e: &El, d: usize, out: &mut String) {
    match e {
        El::Text(t) => {
            let t = collapse(t);
            if !t.trim().is_empty() {
                out.push_str(&format!("{}{}\n", ind(d), esc_text(t.trim())));
            }
        }
        El::Tag { tag, attrs, children } => {
            let a: String = attrs.iter().map(|(n, v)| format!(" {n}=\"{}\"", esc_attr(v))).collect();
            if VOID.contains(&tag.as_str()) {
                out.push_str(&format!("{}<{tag}{a}>\n", ind(d)));
            } else if children.is_empty() {
                out.push_str(&format!("{}<{tag}{a}></{tag}>\n", ind(d)));
            } else if inline_only(children) {
                out.push_str(&format!("{}<{tag}{a}>{}</{tag}>\n", ind(d), inline_html(children).trim()));
            } else {
                out.push_str(&format!("{}<{tag}{a}>\n", ind(d)));
                for c in children {
                    html_of(c, d + 1, out);
                }
                out.push_str(&format!("{}</{tag}>\n", ind(d)));
            }
        }
    }
}

fn inline_html(children: &[El]) -> String {
    let mut s = String::new();
    for c in children {
        match c {
            El::Text(t) => s.push_str(&esc_text(&collapse(t))),
            El::Tag { tag, attrs, children } => {
                let a: String = attrs.iter().map(|(n, v)| format!(" {n}=\"{}\"", esc_attr(v))).collect();
                if VOID.contains(&tag.as_str()) {
                    s.push_str(&format!("<{tag}{a}>"));
                } else {
                    s.push_str(&format!("<{tag}{a}>{}</{tag}>", inline_html(children)));
                }
            }
        }
    }
    s
}

fn collapse(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut space = false;
    for c in t.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

// ---- JSX ----

fn jsx_name(n: &str, svg: bool) -> String {
    match n {
        "class" => "className".into(),
        "for" => "htmlFor".into(),
        "tabindex" => "tabIndex".into(),
        "readonly" => "readOnly".into(),
        "maxlength" => "maxLength".into(),
        "colspan" => "colSpan".into(),
        "rowspan" => "rowSpan".into(),
        "srcset" => "srcSet".into(),
        "crossorigin" => "crossOrigin".into(),
        "autocomplete" => "autoComplete".into(),
        "xlink:href" => "xlinkHref".into(),
        "xml:space" => "xmlSpace".into(),
        "xmlns:xlink" => "xmlnsXlink".into(),
        "viewbox" => "viewBox".into(),
        _ if n.starts_with("data-") || n.starts_with("aria-") => n.into(),
        _ if svg || n.contains('-') || n.contains(':') => camel(n),
        _ => n.into(),
    }
}

fn camel(n: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in n.chars() {
        if c == '-' || c == ':' {
            up = true;
        } else if up {
            out.push(c.to_ascii_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// A JS string literal.
fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn style_object(decls: &[(String, String)]) -> String {
    let parts: Vec<String> = decls
        .iter()
        .map(|(k, v)| {
            let key = if k.starts_with("--") { js_str(k) } else { camel(k) };
            format!("{key}: {}", js_str(v))
        })
        .collect();
    format!("{{ {} }}", parts.join(", "))
}

fn jsx_attrs(attrs: &[(String, String)], tailwind: bool, svg: bool) -> String {
    let mut out = String::new();
    let mut class: Vec<String> = Vec::new();
    let mut style: Vec<(String, String)> = Vec::new();
    for (n, v) in attrs {
        match n.as_str() {
            "class" => class.extend(v.split_whitespace().map(str::to_owned)),
            "style" => style.extend(split(v)),
            // An SVG's pixel size becomes size classes in Tailwind (w-4 h-4), as its styles do;
            // otherwise a connector or icon reads the same in JSX and Tailwind.
            "width" | "height" if tailwind && svg && v.trim().parse::<f64>().is_ok() => {
                style.push((n.clone(), format!("{}px", v.trim())));
            }
            _ => {
                let name = jsx_name(n, svg);
                if v.is_empty() && matches!(n.as_str(), "disabled" | "checked" | "hidden" | "required" | "readonly" | "autofocus" | "multiple" | "selected") {
                    out.push_str(&format!(" {name}"));
                } else if name == "tabIndex" && v.parse::<i32>().is_ok() {
                    out.push_str(&format!(" {name}={{{v}}}"));
                } else {
                    out.push_str(&format!(" {name}={}", js_str(v)));
                }
            }
        }
    }
    if tailwind && !style.is_empty() {
        let (classes, rest) = to_tailwind(&style);
        class.extend(classes);
        style = rest;
    }
    if !class.is_empty() {
        out.push_str(&format!(" className={}", js_str(&class.join(" "))));
    }
    if !style.is_empty() {
        out.push_str(&format!(" style={{{}}}", style_object(&style)));
    }
    out
}

fn jsx_text(t: &str) -> String {
    if t.chars().any(|c| "{}<>".contains(c)) {
        format!("{{{}}}", js_str(t))
    } else {
        t.to_owned()
    }
}

fn jsx_inline(children: &[El], tailwind: bool, svg: bool) -> String {
    let mut s = String::new();
    for c in children {
        match c {
            El::Text(t) => s.push_str(&jsx_text(&collapse(t))),
            El::Tag { tag, attrs, children } => {
                let a = jsx_attrs(attrs, tailwind, svg);
                if VOID.contains(&tag.as_str()) || children.is_empty() {
                    s.push_str(&format!("<{tag}{a} />"));
                } else {
                    s.push_str(&format!("<{tag}{a}>{}</{tag}>", jsx_inline(children, tailwind, svg)));
                }
            }
        }
    }
    s
}

fn jsx_of(e: &El, d: usize, tailwind: bool, in_svg: bool, out: &mut String) {
    match e {
        El::Text(t) => {
            let t = collapse(t);
            if !t.trim().is_empty() {
                out.push_str(&format!("{}{}\n", ind(d), jsx_text(t.trim())));
            }
        }
        El::Tag { tag, attrs, children } => {
            let svg = in_svg || tag == "svg";
            // Classes only on HTML; an SVG's own drawing keeps its attributes.
            let a = jsx_attrs(attrs, tailwind && (!in_svg || tag == "svg"), svg);
            let children: Vec<&El> = children.iter().filter(|c| !matches!(c, El::Text(t) if t.trim().is_empty() && svg)).collect();
            if VOID.contains(&tag.as_str()) || children.is_empty() {
                out.push_str(&format!("{}<{tag}{a} />\n", ind(d)));
            } else if children.iter().all(|c| match c {
                El::Text(_) => true,
                El::Tag { tag, children, .. } => INLINE.contains(&tag.as_str()) && inline_only(children),
            }) && !svg
            {
                let owned: Vec<El> = children.into_iter().cloned().collect();
                out.push_str(&format!("{}<{tag}{a}>{}</{tag}>\n", ind(d), jsx_inline(&owned, tailwind, svg).trim()));
            } else {
                out.push_str(&format!("{}<{tag}{a}>\n", ind(d)));
                for c in children {
                    jsx_of(c, d + 1, tailwind, svg, out);
                }
                out.push_str(&format!("{}</{tag}>\n", ind(d)));
            }
        }
    }
}

fn compact_tree(e: &mut El) {
    if let El::Tag { attrs, children, .. } = e {
        if let Some((_, style)) = attrs.iter_mut().find(|(n, _)| n == "style") {
            *style = compact(split(style)).into_iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("; ");
        }
        for c in children {
            compact_tree(c);
        }
    }
}

/// Four equal longhands become their shorthand (computed styles, as a pulled section has them,
/// spell every side out), in the place of the first one.
pub fn compact(mut d: Vec<(String, String)>) -> Vec<(String, String)> {
    let groups: [(&str, [&str; 4]); 7] = [
        ("border-width", ["border-top-width", "border-right-width", "border-bottom-width", "border-left-width"]),
        ("border-style", ["border-top-style", "border-right-style", "border-bottom-style", "border-left-style"]),
        ("border-color", ["border-top-color", "border-right-color", "border-bottom-color", "border-left-color"]),
        ("border-radius", ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"]),
        ("padding", ["padding-top", "padding-right", "padding-bottom", "padding-left"]),
        ("margin", ["margin-top", "margin-right", "margin-bottom", "margin-left"]),
        ("inset", ["top", "right", "bottom", "left"]),
    ];
    for (short, longs) in groups {
        if d.iter().any(|(k, _)| k == short) {
            continue;
        }
        let vals: Vec<Option<&String>> = longs.iter().map(|l| d.iter().find(|(k, _)| k == l).map(|(_, v)| v)).collect();
        if let Some(first) = vals[0]
            && vals.iter().all(|v| *v == Some(first))
        {
            let v = first.clone();
            let at = d.iter().position(|(k, _)| k == longs[0]).unwrap_or(0);
            d.retain(|(k, _)| !longs.contains(&k.as_str()));
            d.insert(at.min(d.len()), (short.to_owned(), v));
        }
    }
    for (short, a, b) in [("gap", "row-gap", "column-gap"), ("overflow", "overflow-x", "overflow-y")] {
        let va = d.iter().find(|(k, _)| k == a).map(|(_, v)| v.clone());
        if va.is_some() && va == d.iter().find(|(k, _)| k == b).map(|(_, v)| v.clone()) && !d.iter().any(|(k, _)| k == short) {
            let at = d.iter().position(|(k, _)| k == a).unwrap_or(0);
            d.retain(|(k, _)| k != a && k != b);
            d.insert(at.min(d.len()), (short.to_owned(), va.unwrap_or_default()));
        }
    }
    d
}

/// `a: b; c: d` into declarations (top-level `;` only).
fn split(style: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut push = |cur: &mut String| {
        if let Some((k, v)) = cur.split_once(':') {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_owned());
            if !k.is_empty() && !v.is_empty() {
                out.push((if k.starts_with("--") { k } else { k.to_ascii_lowercase() }, v));
            }
        }
        cur.clear();
    };
    for c in style.chars() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                cur.push(c);
            }
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth -= 1;
                cur.push(c);
            }
            ';' if depth <= 0 => push(&mut cur),
            _ => cur.push(c),
        }
    }
    push(&mut cur);
    out
}

// ---- Tailwind v4 classes (after Straye) ----

/// `[value]` with spaces as underscores.
fn arb(v: &str) -> String {
    format!("[{}]", v.trim().replace('_', "\\_").split_whitespace().collect::<Vec<_>>().join("_"))
}

fn token_of(v: &str) -> Option<String> {
    let t = v.trim();
    let inner = t.strip_prefix("var(")?.strip_suffix(')')?.trim();
    let name = inner.strip_prefix("--")?;
    (!name.contains([',', ' ', '('])).then(|| name.to_owned())
}

fn px(v: &str) -> Option<f64> {
    let t = v.trim();
    if t == "0" {
        return Some(0.0);
    }
    t.strip_suffix("px")?.trim().parse().ok()
}

/// A token in `namespace` becomes its short name, another the `(--name)` form, else `literal`.
fn themed(v: &str, namespace: &str, literal: impl Fn(&str) -> String) -> String {
    match token_of(v) {
        Some(t) => match t.strip_prefix(&format!("{namespace}-")) {
            Some(short) => short.to_owned(),
            None => format!("(--{t})"),
        },
        None => literal(v),
    }
}

/// Tailwind's spacing scale is 0.25rem steps: even pixel values map to it.
fn spacing(v: &str) -> Option<String> {
    if let Some(t) = token_of(v) {
        return Some(t.strip_prefix("spacing-").map_or(format!("(--{t})"), str::to_owned));
    }
    match px(v) {
        None => Some(if v.trim() == "auto" { "auto".into() } else { arb(v) }),
        Some(n) if n.abs() == 1.0 => Some("px".into()),
        Some(n) if n.fract() == 0.0 && (n as i64) % 2 == 0 => Some(fmt_num(n.abs() / 4.0)),
        Some(n) => Some(arb(&format!("{}px", fmt_num(n.abs())))),
    }
}

fn fmt_num(n: f64) -> String {
    let r = (n * 1000.0).round() / 1000.0;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") }
}

fn signed(prefix: &str, v: &str) -> Option<String> {
    let n = px(v);
    let s = spacing(&n.map_or(v.to_owned(), |n| format!("{}px", n.abs())))?;
    Some(if n.is_some_and(|n| n < 0.0) { format!("-{prefix}-{s}") } else { format!("{prefix}-{s}") })
}

/// A comma outside parentheses: several background layers.
fn top_comma(v: &str) -> bool {
    let mut depth = 0i32;
    for c in v.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

fn color(v: &str) -> String {
    let l = v.trim().to_ascii_lowercase();
    match l.as_str() {
        "currentcolor" => "current".into(),
        "white" | "black" | "transparent" | "inherit" => l,
        _ => arb(v),
    }
}

fn size(v: &str) -> String {
    let t = v.trim();
    match t {
        "100%" => return "full".into(),
        "fit-content" => return "fit".into(),
        "max-content" => return "max".into(),
        "min-content" => return "min".into(),
        "auto" => return "auto".into(),
        "100vw" | "100vh" => return "screen".into(),
        "100dvh" => return "dvh".into(),
        _ => {}
    }
    if let Some(tk) = token_of(t) {
        return tk.strip_prefix("container-").or_else(|| tk.strip_prefix("spacing-")).map_or(format!("(--{tk})"), str::to_owned);
    }
    if px(t) == Some(1.0) {
        return "px".into();
    }
    if let Some(n) = px(t)
        && n.fract() == 0.0
        && (n as i64) % 4 == 0
        && n <= 384.0
    {
        return fmt_num(n / 4.0);
    }
    arb(t)
}

fn radius(v: &str) -> String {
    if let Some(t) = token_of(v) {
        return t.strip_prefix("radius-").map_or(format!("rounded-(--{t})"), |s| format!("rounded-{s}"));
    }
    match px(v) {
        Some(n) if n >= 9999.0 => "rounded-full".into(),
        Some(0.0) => "rounded-none".into(),
        _ if v.trim() == "50%" => "rounded-full".into(),
        _ => format!("rounded-{}", arb(v)),
    }
}

fn sides(v: &str) -> Option<[String; 4]> {
    let parts: Vec<&str> = v.split_whitespace().collect();
    let p = |i: usize| parts.get(i).map(|s| s.to_string());
    match parts.len() {
        1 => Some([p(0)?, p(0)?, p(0)?, p(0)?]),
        2 => Some([p(0)?, p(1)?, p(0)?, p(1)?]),
        3 => Some([p(0)?, p(1)?, p(2)?, p(1)?]),
        4 => Some([p(0)?, p(1)?, p(2)?, p(3)?]),
        _ => None,
    }
}

/// The shortest classes for four sides (`p`, `m`).
fn side_classes(prefix: &str, s: &[String; 4], allow_negative: bool) -> Option<Vec<String>> {
    let cls = |v: &str, suffix: &str| -> Option<String> {
        let n = px(v);
        if n.is_some_and(|n| n < 0.0) && !allow_negative {
            return None;
        }
        let sc = spacing(&n.map_or(v.to_owned(), |n| format!("{}px", n.abs())))?;
        let base = format!("{prefix}{suffix}-{sc}");
        Some(if n.is_some_and(|n| n < 0.0) { format!("-{base}") } else { base })
    };
    let [t, r, b, l] = s;
    let zero = |v: &str| px(v) == Some(0.0);
    let mut out = Vec::new();
    if t == r && r == b && b == l {
        if !zero(t) {
            out.push(cls(t, "")?);
        }
        return Some(out);
    }
    if t == b {
        if !zero(t) {
            out.push(cls(t, "y")?);
        }
    } else {
        if !zero(t) {
            out.push(cls(t, "t")?);
        }
        if !zero(b) {
            out.push(cls(b, "b")?);
        }
    }
    if l == r {
        if !zero(l) {
            out.push(cls(l, "x")?);
        }
    } else {
        if !zero(r) {
            out.push(cls(r, "r")?);
        }
        if !zero(l) {
            out.push(cls(l, "l")?);
        }
    }
    Some(out)
}

fn weight(v: &str) -> Option<&'static str> {
    Some(match v {
        "100" => "thin",
        "200" => "extralight",
        "300" => "light",
        "400" | "normal" => "normal",
        "500" => "medium",
        "600" => "semibold",
        "700" | "bold" => "bold",
        "800" => "extrabold",
        "900" => "black",
        _ => return None,
    })
}

fn justify(v: &str) -> Option<&'static str> {
    Some(match v {
        "flex-start" | "start" => "start",
        "center" => "center",
        "flex-end" | "end" => "end",
        "space-between" => "between",
        "space-around" => "around",
        "space-evenly" => "evenly",
        "stretch" => "stretch",
        "normal" => "normal",
        _ => return None,
    })
}

fn align(v: &str) -> Option<&'static str> {
    Some(match v {
        "flex-start" | "start" => "start",
        "center" => "center",
        "flex-end" | "end" => "end",
        "baseline" => "baseline",
        "stretch" => "stretch",
        _ => return None,
    })
}

/// Declarations to classes; what has no clean class stays inline (`rest`).
pub fn to_tailwind(decls: &[(String, String)]) -> (Vec<String>, Vec<(String, String)>) {
    let mut styles: Vec<(String, String)> = decls.to_vec();
    let mut classes: Vec<String> = Vec::new();
    let mut rest: Vec<(String, String)> = Vec::new();
    let get = |s: &Vec<(String, String)>, k: &str| s.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let del = |s: &mut Vec<(String, String)>, k: &str| s.retain(|(n, _)| n != k);
    macro_rules! take {
        ($prop:expr, $f:expr) => {{
            if let Some(v) = get(&styles, $prop) {
                let f: &dyn Fn(&str) -> Option<Vec<String>> = &$f;
                match f(v.trim()) {
                    Some(c) => classes.extend(c),
                    None => rest.push(($prop.to_owned(), v.clone())),
                }
                del(&mut styles, $prop);
            }
        }};
    }
    let one = |s: String| Some(vec![s]);
    // A plain-colour `background` and `background-color` both set the colour: the later wins.
    if let (Some(bi), Some(ci)) = (styles.iter().position(|(k, _)| k == "background"), styles.iter().position(|(k, _)| k == "background-color")) {
        let v = styles[bi].1.trim().to_ascii_lowercase();
        let plain = !v.contains('(') || v.starts_with("var(") || v.starts_with("rgb") || v.starts_with("hsl") || v.starts_with("oklch");
        if plain && !v.contains(' ') {
            styles.remove(if bi > ci { ci } else { bi });
        }
    }
    if get(&styles, "box-sizing").as_deref() == Some("border-box") {
        del(&mut styles, "box-sizing");
    }
    take!("display", |v| match v {
        "flex" | "block" | "inline-block" | "inline-flex" | "grid" | "inline-grid" | "inline" | "contents" => one(v.to_owned()),
        "none" => one("hidden".into()),
        _ => None,
    });
    take!("position", |v| matches!(v, "absolute" | "relative" | "fixed" | "sticky" | "static").then(|| vec![v.to_owned()]));
    for (p, pre) in [("top", "top"), ("right", "right"), ("bottom", "bottom"), ("left", "left"), ("inset", "inset")] {
        take!(p, |v| signed(pre, v).map(|c| vec![c]));
    }
    take!("z-index", |v| v.parse::<i64>().ok().map(|n| vec![if n < 0 { format!("-z-{}", -n) } else { format!("z-{n}") }]));
    take!("flex-direction", |v| match v {
        "row" => Some(vec![]),
        "column" => one("flex-col".into()),
        "row-reverse" => one("flex-row-reverse".into()),
        "column-reverse" => one("flex-col-reverse".into()),
        _ => None,
    });
    take!("flex-wrap", |v| match v {
        "wrap" => one("flex-wrap".into()),
        "nowrap" => Some(vec![]),
        "wrap-reverse" => one("flex-wrap-reverse".into()),
        _ => None,
    });
    take!("justify-content", |v| justify(v).map(|j| vec![format!("justify-{j}")]));
    take!("align-items", |v| align(v).map(|j| vec![format!("items-{j}")]));
    take!("align-content", |v| justify(v).map(|j| vec![format!("content-{j}")]));
    take!("align-self", |v| if v == "auto" { one("self-auto".into()) } else { align(v).map(|j| vec![format!("self-{j}")]) });
    take!("flex-grow", |v| match v {
        "1" => one("grow".into()),
        "0" => one("grow-0".into()),
        _ => None,
    });
    take!("flex-shrink", |v| match v {
        "1" => one("shrink".into()),
        "0" => one("shrink-0".into()),
        _ => None,
    });
    take!("flex-basis", |v| spacing(v).map(|s| vec![format!("basis-{s}")]));
    take!("flex", |v| match v {
        "1" | "1 1 0%" | "1 1 0px" | "1 1 0" => one("flex-1".into()),
        "none" => one("flex-none".into()),
        "auto" => one("flex-auto".into()),
        _ => None,
    });
    take!("gap", |v| {
        let parts: Vec<&str> = v.split_whitespace().collect();
        if parts.len() == 2 {
            Some(vec![format!("gap-y-{}", spacing(parts[0])?), format!("gap-x-{}", spacing(parts[1])?)])
        } else {
            spacing(v).map(|s| vec![format!("gap-{s}")])
        }
    });
    take!("row-gap", |v| spacing(v).map(|s| vec![format!("gap-y-{s}")]));
    take!("column-gap", |v| spacing(v).map(|s| vec![format!("gap-x-{s}")]));
    for (p, pre) in [("grid-template-columns", "grid-cols"), ("grid-template-rows", "grid-rows")] {
        take!(p, |v| {
            let compact = v.split_whitespace().collect::<Vec<_>>().join(" ");
            if let Some(n) = compact.strip_prefix("repeat(").and_then(|r| r.split_once(',')).and_then(|(n, rest)| {
                let r = rest.trim().trim_end_matches(')').replace(' ', "");
                (r == "minmax(0,1fr)" || r == "minmax(0px,1fr)" || r == "1fr").then(|| n.trim().to_owned())
            }) {
                return one(format!("{pre}-{n}"));
            }
            one(format!("{pre}-{}", arb(&v.replace(", ", ","))))
        });
    }
    take!("grid-column", |v| match v {
        "1 / -1" => one("col-span-full".into()),
        _ => v.strip_prefix("span ").and_then(|n| n.trim().parse::<u32>().ok()).map(|n| vec![format!("col-span-{n}")]),
    });
    take!("grid-row", |v| v.strip_prefix("span ").and_then(|n| n.trim().parse::<u32>().ok()).map(|n| vec![format!("row-span-{n}")]));
    take!("place-items", |v| matches!(v, "start" | "end" | "center" | "stretch" | "baseline").then(|| vec![format!("place-items-{v}")]));
    take!("justify-items", |v| matches!(v, "start" | "end" | "center" | "stretch").then(|| vec![format!("justify-items-{v}")]));
    take!("justify-self", |v| matches!(v, "start" | "end" | "center" | "stretch" | "auto").then(|| vec![format!("justify-self-{v}")]));

    // Padding and margin: the shorthand merged with its longhands, then the shortest classes.
    for (short, pre, neg) in [("padding", "p", false), ("margin", "m", true)] {
        let longs = [format!("{short}-top"), format!("{short}-right"), format!("{short}-bottom"), format!("{short}-left")];
        let has = get(&styles, short).is_some() || longs.iter().any(|l| get(&styles, l).is_some());
        if !has {
            continue;
        }
        let base = match get(&styles, short) {
            Some(v) => sides(&v),
            None => Some(["0".to_owned(), "0".to_owned(), "0".to_owned(), "0".to_owned()]),
        };
        let merged = base.map(|b| {
            let mut s = b;
            for (i, l) in longs.iter().enumerate() {
                if let Some(v) = get(&styles, l) {
                    s[i] = v;
                }
            }
            s
        });
        match merged.and_then(|s| side_classes(pre, &s, neg)) {
            Some(c) => classes.extend(c),
            None => {
                for k in std::iter::once(short.to_owned()).chain(longs.iter().cloned()) {
                    if let Some(v) = get(&styles, &k) {
                        rest.push((k, v));
                    }
                }
            }
        }
        del(&mut styles, short);
        for l in &longs {
            del(&mut styles, l);
        }
    }
    for (p, pre) in [("width", "w"), ("height", "h"), ("min-width", "min-w"), ("max-width", "max-w"), ("min-height", "min-h"), ("max-height", "max-h")] {
        take!(p, |v| one(format!("{pre}-{}", size(v))));
    }
    take!("aspect-ratio", |v| match v {
        "1" | "1 / 1" => one("aspect-square".into()),
        "16 / 9" => one("aspect-video".into()),
        _ => one(format!("aspect-{}", arb(v))),
    });
    take!("overflow", |v| matches!(v, "hidden" | "clip" | "visible" | "auto" | "scroll").then(|| vec![format!("overflow-{v}")]));
    take!("font-family", |v| token_of(v).map(|t| vec![if t.starts_with("font-") { t } else { format!("font-(family-name:--{t})") }]));
    take!("font-size", |v| one(match token_of(v) {
        Some(t) if t.starts_with("text-") => t,
        Some(t) => format!("text-(length:--{t})"),
        None => format!("text-{}", arb(v)),
    }));
    take!("font-weight", |v| one(match token_of(v) {
        Some(t) => format!("font-(--{t})"),
        None => weight(v).map_or(format!("font-{}", arb(v)), |w| format!("font-{w}")),
    }));
    take!("font-style", |v| match v {
        "italic" => one("italic".into()),
        "normal" => one("not-italic".into()),
        _ => None,
    });
    take!("line-height", |v| one(match token_of(v) {
        Some(t) => format!("leading-(--{t})"),
        None if v == "normal" => "leading-normal".into(),
        None => format!("leading-{}", arb(v)),
    }));
    take!("letter-spacing", |v| one(match token_of(v) {
        Some(t) => format!("tracking-(--{t})"),
        None if matches!(v, "normal" | "0" | "0em" | "0px") => "tracking-normal".into(),
        None => format!("tracking-{}", arb(v)),
    }));
    take!("text-align", |v| matches!(v, "left" | "center" | "right" | "justify" | "start" | "end").then(|| vec![format!("text-{v}")]));
    take!("text-transform", |v| match v {
        "uppercase" | "lowercase" | "capitalize" => one(v.to_owned()),
        "none" => one("normal-case".into()),
        _ => None,
    });
    take!("white-space", |v| matches!(v, "normal" | "nowrap" | "pre" | "pre-line" | "pre-wrap" | "break-spaces").then(|| vec![format!("whitespace-{v}")]));
    take!("text-wrap", |v| matches!(v, "wrap" | "nowrap" | "balance" | "pretty").then(|| vec![format!("text-{v}")]));
    take!("text-overflow", |v| match v {
        "ellipsis" => one("text-ellipsis".into()),
        "clip" => one("text-clip".into()),
        _ => None,
    });
    for p in ["text-decoration-line", "text-decoration"] {
        take!(p, |v| match v {
            "underline" | "overline" | "line-through" => one(v.to_owned()),
            "none" => one("no-underline".into()),
            _ => None,
        });
    }
    take!("color", |v| one(format!("text-{}", themed(v, "color", color))));
    take!("background-color", |v| one(format!("bg-{}", themed(v, "color", color))));
    take!("background", |v| {
        // A plain colour or a single gradient; layered backgrounds stay inline.
        let l = v.trim();
        if token_of(l).is_some() || l.starts_with('#') || l.starts_with("rgb") || l.starts_with("hsl") || l.starts_with("oklch") || matches!(l, "white" | "black" | "transparent") {
            one(format!("bg-{}", themed(l, "color", color)))
        } else if (l.starts_with("linear-gradient(") || l.starts_with("radial-gradient(")) && !top_comma(l) {
            one(format!("bg-{}", arb(l)))
        } else {
            None
        }
    });
    take!("background-image", |v| if v == "none" {
        one("bg-none".into())
    } else if !top_comma(v) {
        one(format!("bg-{}", arb(&v.replace('"', "'"))))
    } else {
        None
    });
    take!("background-size", |v| one(if matches!(v, "cover" | "contain" | "auto") { format!("bg-{v}") } else { format!("bg-size-{}", arb(v)) }));
    take!("background-position", |v| one(match v {
        "center" | "50% 50%" | "center center" => "bg-center".into(),
        "top" | "bottom" | "left" | "right" => format!("bg-{v}"),
        _ => format!("bg-position-{}", arb(v)),
    }));
    take!("background-repeat", |v| match v {
        "no-repeat" => one("bg-no-repeat".into()),
        "repeat" => one("bg-repeat".into()),
        _ => None,
    });
    take!("opacity", |v| v.parse::<f64>().ok().map(|n| {
        let pc = (n * 1000.0).round() / 10.0;
        vec![if pc.fract() == 0.0 { format!("opacity-{}", pc as i64) } else { format!("opacity-{}", arb(v)) }]
    }));
    take!("border-radius", |v| one(if v.split_whitespace().count() == 1 { radius(v) } else { format!("rounded-{}", arb(v)) }));
    for (p, pre) in [("border-top-left-radius", "rounded-tl"), ("border-top-right-radius", "rounded-tr"), ("border-bottom-right-radius", "rounded-br"), ("border-bottom-left-radius", "rounded-bl")] {
        take!(p, |v| one(radius(v).replacen("rounded", pre, 1)));
    }
    let bw = |pre: &'static str| {
        move |v: &str| -> Option<Vec<String>> {
            Some(vec![match px(v) {
                Some(1.0) => pre.to_owned(),
                Some(n) if [0.0, 2.0, 4.0, 8.0].contains(&n) => format!("{pre}-{}", n as i64),
                _ => format!("{pre}-{}", arb(v)),
            }])
        }
    };
    take!("border-width", bw("border"));
    take!("border-top-width", bw("border-t"));
    take!("border-right-width", bw("border-r"));
    take!("border-bottom-width", bw("border-b"));
    take!("border-left-width", bw("border-l"));
    take!("border-style", |v| match v {
        "solid" => Some(vec![]),
        "dashed" | "dotted" | "double" | "none" | "hidden" => one(format!("border-{v}")),
        _ => None,
    });
    take!("border-color", |v| one(format!("border-{}", themed(v, "color", color))));
    take!("box-shadow", |v| one(if v == "none" { "shadow-none".into() } else { format!("shadow-{}", arb(v)) }));
    take!("cursor", |v| v.chars().all(|c| c.is_ascii_lowercase() || c == '-').then(|| vec![format!("cursor-{v}")]));
    take!("pointer-events", |v| matches!(v, "none" | "auto").then(|| vec![format!("pointer-events-{v}")]));
    take!("object-fit", |v| matches!(v, "contain" | "cover" | "fill" | "none" | "scale-down").then(|| vec![format!("object-{v}")]));
    take!("mix-blend-mode", |v| v.chars().all(|c| c.is_ascii_lowercase() || c == '-').then(|| vec![format!("mix-blend-{v}")]));
    take!("backdrop-filter", |v| v.strip_prefix("blur(").and_then(|r| r.strip_suffix(')')).filter(|r| !r.contains(' ')).map(|r| vec![format!("backdrop-blur-{}", arb(r))]));
    take!("filter", |v| v.strip_prefix("blur(").and_then(|r| r.strip_suffix(')')).filter(|r| !r.contains(' ')).map(|r| vec![format!("blur-{}", arb(r))]));
    rest.extend(styles);
    (classes, rest)
}

// ---- Agent-native Component codegen (Paper-inspired real code sync) ----

/// Converts a property or slot name ("Show icon", "primary-cta") into a valid camelCase JS identifier.
pub fn prop_ident(raw: &str) -> String {
    let words: Vec<&str> = raw.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return "prop".into();
    }
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        let mut chars = w.chars();
        if let Some(first) = chars.next() {
            if i == 0 {
                out.push(first.to_ascii_lowercase());
            } else {
                out.push(first.to_ascii_uppercase());
            }
            out.push_str(chars.as_str());
        }
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("p{out}")
    } else {
        out
    }
}

/// Converts a component name ("Plant card") into a PascalCase JSX component name (`PlantCard`).
pub fn component_ident(raw: &str) -> String {
    pascal(raw)
}

/// Names React reserves on every component, and JavaScript's reserved words: a prop, slot or
/// variant predicate never takes one (a "Style" variant prop would clash with `style`).
const RESERVED_IDENTS: &[&str] = &[
    "className", "style", "key", "ref", "break", "case", "catch", "class", "const", "continue", "debugger", "default",
    "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for", "function", "if", "import", "in",
    "instanceof", "new", "null", "return", "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void",
    "while", "with", "yield", "let", "static", "implements", "interface", "package", "private", "protected", "public",
    "await", "React", "props",
];

/// The JavaScript names of a component's props, slots and variant predicates, allocated once so
/// they are unique and valid. The definition and every instance usage build it the same way.
struct ComponentIdents {
    props: std::collections::HashMap<String, String>,
    /// By lowercase slot name: slots that share a name share one prop.
    slots: std::collections::HashMap<String, String>,
    used: std::collections::HashSet<String>,
}

impl ComponentIdents {
    fn new(c: &crate::components::Component, slots: &[crate::components::SlotInfo]) -> ComponentIdents {
        let mut ids = ComponentIdents {
            props: Default::default(),
            slots: Default::default(),
            used: RESERVED_IDENTS.iter().map(|s| (*s).to_owned()).collect(),
        };
        let mut names: Vec<String> = slots.iter().map(|s| s.name.trim().to_ascii_lowercase()).collect();
        names.sort();
        names.dedup();
        // `children` first: it is the one slot JSX fills between the tags, so it keeps its name.
        if let Some(i) = names.iter().position(|n| n == "children" || n == "content") {
            let n = names.remove(i);
            let id = ids.unique("children");
            ids.slots.insert(n, id);
        }
        for p in &c.props {
            if !ids.props.contains_key(&p.name) {
                let id = ids.unique(&prop_ident(&p.name));
                ids.props.insert(p.name.clone(), id);
            }
        }
        for n in names {
            if !ids.slots.contains_key(&n) {
                let id = ids.unique(&prop_ident(&n));
                ids.slots.insert(n, id);
            }
        }
        ids
    }

    fn slot(&self, name: &str) -> Option<&str> {
        let key = name.trim().to_ascii_lowercase();
        let key = if key == "content" && !self.slots.contains_key("content") { "children".to_owned() } else { key };
        self.slots.get(&key).map(String::as_str)
    }

    fn unique(&mut self, base: &str) -> String {
        let base = if RESERVED_IDENTS.contains(&base) { format!("{base}Value") } else { base.to_owned() };
        if self.used.insert(base.clone()) {
            return base;
        }
        (2..).map(|n| format!("{base}{n}")).find(|c| self.used.insert(c.clone())).unwrap_or(base)
    }
}

/// The code names of a component's props, in order, as its generated code declares them.
pub fn code_prop_names(c: &crate::components::Component, slots: &[crate::components::SlotInfo]) -> Vec<String> {
    let ids = ComponentIdents::new(c, slots);
    c.props.iter().filter_map(|p| ids.props.get(&p.name).cloned()).collect()
}

/// Generates a real, typed React/TSX component with props, variant branches, boolean toggles,
/// text interpolation, and named slots (`React.ReactNode`).
pub fn generate_component(
    c: &crate::components::Component,
    main_nodes: &[crate::model::NodeData],
    format: Format,
) -> String {
    use crate::components::{PropKind, l, link, slots_in};
    use std::collections::{HashMap, HashSet};

    let Some(root) = main_nodes.first() else {
        return String::new();
    };
    if format == Format::Html {
        let html = render_nodes_html(main_nodes, &root.id);
        return generate(&html, Format::Html, Some(&c.name), None);
    }
    let tailwind = format == Format::Tailwind;
    let comp_name = component_ident(
        c.code
            .as_ref()
            .map(|r| r.export.as_str())
            .filter(|e| !e.is_empty() && *e != "default")
            .unwrap_or(&c.name),
    );
    let slots = slots_in(main_nodes);

    // One allocation for the definition and every usage, so names never clash (D-218).
    let mut ids = ComponentIdents::new(c, &slots);
    let prop_names = ids.props.clone();

    let mut iface_lines: Vec<String> = Vec::new();
    let mut param_lines: Vec<String> = Vec::new();
    // Sliders and colours: the CSS variable on the root, and the expression it gets.
    let mut dials: Vec<(String, String)> = Vec::new();

    for p in &c.props {
        let Some(ident) = prop_names.get(&p.name).cloned() else { continue };
        match p.kind {
            PropKind::Variant => {
                let union = p
                    .options
                    .iter()
                    .map(|o| js_str(o))
                    .collect::<Vec<_>>()
                    .join(" | ");
                iface_lines.push(format!("  {ident}?: {union};"));
                param_lines.push(format!("  {ident} = {},", js_str(&p.default)));
            }
            PropKind::Boolean => {
                iface_lines.push(format!("  {ident}?: boolean;"));
                let def = if p.default == "false" { "false" } else { "true" };
                param_lines.push(format!("  {ident} = {def},"));
            }
            PropKind::Text => {
                iface_lines.push(format!("  {ident}?: string;"));
                let def = if !p.default.is_empty() {
                    p.default.clone()
                } else {
                    p.targets
                        .first()
                        .and_then(|tid| main_nodes.iter().find(|n| &n.id == tid))
                        .map(|n| crate::model::runs_text(&n.text))
                        .unwrap_or_default()
                };
                param_lines.push(format!("  {ident} = {},", js_str(&def)));
            }
            PropKind::Swap => {
                iface_lines.push(format!("  {ident}?: React.ReactNode;"));
                param_lines.push(format!("  {ident},"));
            }
            PropKind::Number => {
                iface_lines.push(format!("  {ident}?: number;"));
                param_lines.push(format!("  {ident} = {},", p.default));
                let unit = p.range().3;
                let v = if unit.is_empty() { ident.clone() } else { format!("`${{{ident}}}{unit}`") };
                dials.push((p.css_var(), v));
            }
            PropKind::Color => {
                iface_lines.push(format!("  {ident}?: string;"));
                param_lines.push(format!("  {ident} = {},", js_str(&p.default)));
                dials.push((p.css_var(), ident.clone()));
            }
        }
    }

    let mut slot_idents: HashMap<String, String> = HashMap::new();
    let mut declared: HashSet<String> = HashSet::new();
    for s in &slots {
        let Some(ident) = ids.slot(&s.name).map(str::to_owned) else { continue };
        slot_idents.insert(s.id.clone(), ident.clone());
        if declared.insert(ident.clone()) {
            iface_lines.push(format!("  {ident}?: React.ReactNode;"));
            param_lines.push(format!("  {ident},"));
        }
    }

    iface_lines.push("  className?: string;".into());
    iface_lines.push("  style?: React.CSSProperties;".into());
    param_lines.push("  className,".into());
    param_lines.push("  style,".into());

    // Build variant predicate variables (`const isTile = variant === "tile";`)
    let mut var_helpers: Vec<(String, String, &crate::components::Variant)> = Vec::new();
    for (vi, v) in c.variants.iter().enumerate() {
        let cond = v
            .when
            .iter()
            .filter_map(|(k, val)| {
                let ident = prop_names.get(k)?;
                Some(format!("{ident} === {}", js_str(val)))
            })
            .collect::<Vec<_>>()
            .join(" && ");
        if cond.is_empty() {
            continue;
        }
        let label = v
            .when
            .iter()
            .map(|(_, val)| pascal(val))
            .collect::<Vec<_>>()
            .join("");
        let var_name = ids.unique(&if label.is_empty() { format!("isVariant{}", vi + 1) } else { format!("is{label}") });
        var_helpers.push((var_name, cond, v));
    }

    let mut children_by_parent: HashMap<&str, Vec<&crate::model::NodeData>> = HashMap::new();
    for n in main_nodes.iter().skip(1) {
        if let Some(p) = n.parent.as_deref() {
            children_by_parent.entry(p).or_default().push(n);
        }
    }
    for kids in children_by_parent.values_mut() {
        kids.sort_by(|a, b| a.order.cmp(&b.order).then(a.id.cmp(&b.id)));
    }

    // Lookup tables for boolean, text, and swap targets.
    let mut bool_target: HashMap<&str, &str> = HashMap::new();
    let mut text_target: HashMap<&str, &str> = HashMap::new();
    let mut swap_target: HashMap<&str, &str> = HashMap::new();
    for p in &c.props {
        let Some(ident) = prop_names.get(&p.name).map(String::as_str) else { continue };
        for t in &p.targets {
            match p.kind {
                PropKind::Boolean => {
                    bool_target.insert(t.as_str(), ident);
                }
                PropKind::Text => {
                    text_target.insert(t.as_str(), ident);
                }
                PropKind::Swap => {
                    swap_target.insert(t.as_str(), ident);
                }
                PropKind::Variant | PropKind::Number | PropKind::Color => {}
            }
        }
    }

    let mut out = String::new();
    if iface_lines.iter().any(|l| l.contains("React.")) {
        out.push_str("import type React from \"react\";\n\n");
    }
    out.push_str(&format!("export interface {comp_name}Props {{\n"));
    for line in &iface_lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("}\n\n");
    out.push_str(&format!("export function {comp_name}({{\n"));
    for line in &param_lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&format!("}}: {comp_name}Props) {{\n"));
    for (vname, cond, _) in &var_helpers {
        out.push_str(&format!("  const {vname} = {cond};\n"));
    }
    out.push_str("  return (\n");

    struct EmitCtx<'a> {
        children: &'a HashMap<&'a str, Vec<&'a crate::model::NodeData>>,
        bool_target: &'a HashMap<&'a str, &'a str>,
        text_target: &'a HashMap<&'a str, &'a str>,
        swap_target: &'a HashMap<&'a str, &'a str>,
        slot_idents: &'a HashMap<String, String>,
        var_helpers: &'a [(String, String, &'a crate::components::Variant)],
        root_id: &'a str,
        dials: &'a [(String, String)],
        tailwind: bool,
    }

    fn emit_node(n: &crate::model::NodeData, depth: usize, ctx: &EmitCtx<'_>, out: &mut String) {
        let bool_prop = ctx.bool_target.get(n.id.as_str()).copied();
        let swap_prop = ctx.swap_target.get(n.id.as_str()).copied();
        let d = if bool_prop.is_some() { depth + 1 } else { depth };
        if let Some(bp) = bool_prop {
            out.push_str(&format!("{}{{{bp} && (\n", ind(depth)));
        }

        // Collect variant deltas that affect this node.
        let mut var_style_deltas: Vec<(&str, Vec<(String, String)>)> = Vec::new();
        let mut var_text_deltas: Vec<(&str, &str)> = Vec::new();
        let mut var_hidden_deltas: Vec<(&str, bool)> = Vec::new();
        for (vname, _, v) in ctx.var_helpers {
            for delta in &v.deltas {
                if delta.node == n.id {
                    if !delta.styles.is_empty() {
                        var_style_deltas.push((vname.as_str(), delta.styles.clone()));
                    }
                    if let Some(t) = delta.text.as_deref() {
                        var_text_deltas.push((vname.as_str(), t));
                    }
                    if let Some(h) = delta.hidden {
                        var_hidden_deltas.push((vname.as_str(), h));
                    }
                }
            }
        }

        let is_root = n.id == ctx.root_id;
        let hide_conds: Vec<String> = var_hidden_deltas
            .iter()
            .filter(|(_, h)| *h)
            .map(|(vname, _)| format!("!{vname}"))
            .collect();
        let d2 = if !hide_conds.is_empty() { d + 1 } else { d };
        if !hide_conds.is_empty() {
            out.push_str(&format!("{}{{{} && (\n", ind(d), hide_conds.join(" && ")));
        }

        if let Some(sp) = swap_prop {
            out.push_str(&format!("{}{{{sp} ?? (\n", ind(d2)));
        }
        let d3 = if swap_prop.is_some() { d2 + 1 } else { d2 };

        let tag = if n.tag.is_empty() || n.tag == "#text" { "span" } else { n.tag.as_str() };
        let svg = tag == "svg";

        // Build clean styles (strip root canvas positioning).
        let mut base_styles: Vec<(String, String)> = n
            .style
            .iter()
            .filter(|(k, _)| !(is_root && (matches!(k.as_str(), "left" | "top" | "translate") || ctx.dials.iter().any(|(v, _)| v == k))))
            .cloned()
            .collect();
        base_styles = compact(base_styles);

        let mut attr_str = String::new();
        for (k, v) in &n.attrs {
            if !keep_attr(k) || k == "class" || k == "style" {
                continue;
            }
            let jn = jsx_name(k, svg);
            attr_str.push_str(&format!(" {jn}={}", js_str(v)));
        }

        let (base_classes, base_rest) = if ctx.tailwind && !svg {
            to_tailwind(&base_styles)
        } else {
            (Vec::new(), base_styles)
        };

        // Compose className (including variant class branches and root `className` prop).
        let mut var_class_exprs: Vec<String> = Vec::new();
        let mut var_inline_exprs: Vec<String> = Vec::new();
        for (vname, styles) in &var_style_deltas {
            let non_empty: Vec<(String, String)> = styles.iter().filter(|(_, v)| !v.is_empty()).cloned().collect();
            if non_empty.is_empty() {
                continue;
            }
            if ctx.tailwind && !svg {
                let (vc, vr) = to_tailwind(&non_empty);
                if !vc.is_empty() {
                    var_class_exprs.push(format!("{vname} && {}", js_str(&vc.join(" "))));
                }
                if !vr.is_empty() {
                    var_inline_exprs.push(format!("...({vname} ? {} : {{}})", style_object(&vr)));
                }
            } else {
                var_inline_exprs.push(format!("...({vname} ? {} : {{}})", style_object(&non_empty)));
            }
        }

        if is_root || !var_class_exprs.is_empty() {
            let mut parts: Vec<String> = Vec::new();
            if !base_classes.is_empty() {
                parts.push(js_str(&base_classes.join(" ")));
            }
            parts.extend(var_class_exprs);
            if is_root {
                parts.push("className".into());
            }
            if parts.len() == 1 && parts[0].starts_with('"') {
                attr_str.push_str(&format!(" className={}", parts[0]));
            } else if !parts.is_empty() {
                attr_str.push_str(&format!(" className={{[{}].filter(Boolean).join(\" \")}}", parts.join(", ")));
            }
        } else if !base_classes.is_empty() {
            attr_str.push_str(&format!(" className={}", js_str(&base_classes.join(" "))));
        }

        if is_root || !var_inline_exprs.is_empty() {
            let mut style_parts: Vec<String> = base_rest
                .iter()
                .map(|(k, v)| {
                    let key = if k.starts_with("--") { js_str(k) } else { camel(k) };
                    format!("{key}: {}", js_str(v))
                })
                .collect();
            style_parts.extend(var_inline_exprs);
            if is_root {
                style_parts.extend(ctx.dials.iter().map(|(k, v)| format!("{}: {v}", js_str(k))));
                style_parts.push("...style".into());
            }
            if is_root && !ctx.dials.is_empty() {
                // React's style type has no custom properties.
                attr_str.push_str(&format!(" style={{{{ {} }} as React.CSSProperties}}", style_parts.join(", ")));
            } else if style_parts.iter().any(|p| p != "...style") {
                attr_str.push_str(&format!(" style={{{{ {} }}}}", style_parts.join(", ")));
            } else if is_root {
                attr_str.push_str(" style={style}");
            }
        } else if !base_rest.is_empty() {
            attr_str.push_str(&format!(" style={{{}}}", style_object(&base_rest)));
        }

        let kids = ctx.children.get(n.id.as_str()).map(Vec::as_slice).unwrap_or(&[]);
        let slot_ident = ctx.slot_idents.get(&n.id);
        let text_prop = ctx.text_target.get(n.id.as_str()).copied();

        if n.kind == crate::model::Kind::Svg {
            let raw = n.svg.as_deref().unwrap_or("");
            if !raw.is_empty() {
                let parsed = parse(raw);
                for el in &parsed {
                    jsx_of(el, d3, ctx.tailwind, true, out);
                }
            } else {
                out.push_str(&format!("{}<svg{attr_str} />\n", ind(d3)));
            }
        } else if let Some(slot_id) = slot_ident {
            out.push_str(&format!("{}<{tag}{attr_str}>\n", ind(d3)));
            if kids.is_empty() && n.text.is_empty() {
                out.push_str(&format!("{}{{{slot_id}}}\n", ind(d3 + 1)));
            } else {
                out.push_str(&format!("{}{{{slot_id} ?? (\n", ind(d3 + 1)));
                if kids.len() > 1 {
                    out.push_str(&format!("{}<>\n", ind(d3 + 2)));
                }
                for k in kids {
                    emit_node(k, if kids.len() > 1 { d3 + 3 } else { d3 + 2 }, ctx, out);
                }
                if kids.is_empty() {
                    let t = crate::model::runs_text(&n.text);
                    if !t.is_empty() {
                        out.push_str(&format!("{}{}\n", ind(d3 + 2), jsx_text(&t)));
                    }
                }
                if kids.len() > 1 {
                    out.push_str(&format!("{}</>\n", ind(d3 + 2)));
                }
                out.push_str(&format!("{})}}\n", ind(d3 + 1)));
            }
            out.push_str(&format!("{}</{tag}>\n", ind(d3)));
        } else if let Some(tp) = text_prop {
            out.push_str(&format!("{}<{tag}{attr_str}>{{{tp}}}</{tag}>\n", ind(d3)));
        } else if !var_text_deltas.is_empty() {
            let base_t = crate::model::runs_text(&n.text);
            let mut expr = js_str(&base_t);
            for (vname, vt) in var_text_deltas.iter().rev() {
                expr = format!("{vname} ? {} : {expr}", js_str(vt));
            }
            out.push_str(&format!("{}<{tag}{attr_str}>{{{expr}}}</{tag}>\n", ind(d3)));
        } else if n.kind == crate::model::Kind::Text {
            let t = crate::model::runs_text(&n.text);
            out.push_str(&format!("{}<{tag}{attr_str}>{}</{tag}>\n", ind(d3), jsx_text(&t)));
        } else if VOID.contains(&tag) || kids.is_empty() {
            out.push_str(&format!("{}<{tag}{attr_str} />\n", ind(d3)));
        } else {
            out.push_str(&format!("{}<{tag}{attr_str}>\n", ind(d3)));
            for k in kids {
                emit_node(k, d3 + 1, ctx, out);
            }
            out.push_str(&format!("{}</{tag}>\n", ind(d3)));
        }

        if swap_prop.is_some() {
            out.push_str(&format!("{})}}\n", ind(d2)));
        }
        if !hide_conds.is_empty() {
            out.push_str(&format!("{})}}\n", ind(d)));
        }
        if bool_prop.is_some() {
            out.push_str(&format!("{})}}\n", ind(depth)));
        }
    }

    let _ = (l::SLOT, link);
    let ctx = EmitCtx {
        children: &children_by_parent,
        bool_target: &bool_target,
        text_target: &text_target,
        swap_target: &swap_target,
        slot_idents: &slot_idents,
        var_helpers: &var_helpers,
        root_id: &root.id,
        dials: &dials,
        tailwind,
    };
    emit_node(root, 2, &ctx, &mut out);
    out.push_str("  );\n}\n");
    out
}

/// Generates clean JSX usage for a component instance (`<PlantCard variant="tile" title="Mint" />`),
/// including its prop values, custom slot content, and any inline overrides.
/// `swap_name` gives a swapped-in component's name from its id (swap values are component ids).
pub fn generate_instance_usage(
    c: &crate::components::Component,
    inst_nodes: &[crate::model::NodeData],
    format: Format,
    swap_name: &dyn Fn(&str) -> Option<String>,
) -> String {
    use crate::components::{PropKind, instance_values, l, link, overrides};
    let Some(root) = inst_nodes.first() else {
        return String::new();
    };
    if format == Format::Html {
        let html = render_nodes_html(inst_nodes, &root.id);
        return generate(&html, Format::Html, Some(&c.name), None);
    }
    let comp_name = component_ident(
        c.code
            .as_ref()
            .map(|r| r.export.as_str())
            .filter(|e| !e.is_empty() && *e != "default")
            .unwrap_or(&c.name),
    );
    let values = instance_values(root);
    // The same names the definition uses: slots named in the instance are the main's slots.
    let slots = crate::components::slots_in(inst_nodes);
    let ids = ComponentIdents::new(c, &slots);
    let mut props_out: Vec<String> = Vec::new();
    for p in &c.props {
        let Some(ident) = ids.props.get(&p.name).cloned() else { continue };
        let val = values
            .iter()
            .find(|(k, _)| k == &p.name)
            .map(|(_, v)| v.as_str())
            .unwrap_or(p.default.as_str());
        match p.kind {
            PropKind::Boolean => {
                let b = val != "false";
                props_out.push(format!("{ident}={{{b}}}"));
            }
            PropKind::Number => props_out.push(format!("{ident}={{{val}}}")),
            PropKind::Variant | PropKind::Text | PropKind::Color => {
                if !val.is_empty() {
                    props_out.push(format!("{ident}={}", js_str(val)));
                }
            }
            PropKind::Swap => {
                if !val.is_empty() {
                    let name = swap_name(val).unwrap_or_else(|| val.to_owned());
                    props_out.push(format!("{ident}={{<{0} />}}", component_ident(&name)));
                }
            }
        }
    }
    // Check if the instance root has style overrides (e.g. layout/colour tweaks without detaching).
    let root_ovs = overrides(root);
    let ov_styles: Vec<(String, String)> = root_ovs
        .iter()
        .filter_map(|f| f.strip_prefix("style:"))
        .filter_map(|k| root.style.iter().find(|(sk, _)| sk == k).cloned())
        .collect();
    if !ov_styles.is_empty() {
        if format == Format::Tailwind {
            let (cls, rest) = to_tailwind(&ov_styles);
            if !cls.is_empty() {
                props_out.push(format!("className={}", js_str(&cls.join(" "))));
            }
            if !rest.is_empty() {
                props_out.push(format!("style={{{}}}", style_object(&rest)));
            }
        } else {
            props_out.push(format!("style={{{}}}", style_object(&ov_styles)));
        }
    }

    // Collect custom slot content added inside the instance.
    let mut children_jsx = String::new();
    let mut named_slot_props: Vec<String> = Vec::new();
    for n in inst_nodes {
        let Some(slot_name) = link(n, l::SLOT) else { continue };
        let slot_kids: Vec<&crate::model::NodeData> = inst_nodes
            .iter()
            .filter(|k| k.parent.as_deref() == Some(n.id.as_str()) && link(k, l::SRC).is_none())
            .collect();
        if slot_kids.is_empty() {
            continue;
        }
        let mut inner_html = String::new();
        for sk in &slot_kids {
            inner_html.push_str(&render_nodes_html(inst_nodes, &sk.id));
        }
        let parsed = parse(&inner_html);
        let mut buf = String::new();
        for el in &parsed {
            jsx_of(el, 1, format == Format::Tailwind, false, &mut buf);
        }
        let ident = ids.slot(slot_name).unwrap_or("children").to_owned();
        if ident == "children" {
            children_jsx.push_str(&buf);
        } else {
            let compact_slot = buf.trim();
            named_slot_props.push(format!("{ident}={{{compact_slot}}}"));
        }
    }
    props_out.extend(named_slot_props);

    let mut out = String::new();
    if let Some(code) = &c.code {
        let import_path = code.path.trim_end_matches(".tsx").trim_end_matches(".jsx");
        out.push_str(&format!("// import {{ {comp_name} }} from \"./{import_path}\"\n"));
    }
    if props_out.is_empty() && children_jsx.is_empty() {
        out.push_str(&format!("<{comp_name} />\n"));
    } else if children_jsx.is_empty() {
        if props_out.len() <= 2 && props_out.iter().map(String::len).sum::<usize>() < 64 {
            out.push_str(&format!("<{comp_name} {} />\n", props_out.join(" ")));
        } else {
            out.push_str(&format!("<{comp_name}\n"));
            for p in &props_out {
                out.push_str(&format!("  {p}\n"));
            }
            out.push_str("/>\n");
        }
    } else {
        if props_out.is_empty() {
            out.push_str(&format!("<{comp_name}>\n"));
        } else {
            out.push_str(&format!("<{comp_name} {}>\n", props_out.join(" ")));
        }
        out.push_str(&children_jsx);
        out.push_str(&format!("</{comp_name}>\n"));
    }
    out
}

/// Minimal HTML serializer for a `NodeData` slice rooted at `root_id` (used internally by component codegen).
fn render_nodes_html(nodes: &[crate::model::NodeData], root_id: &str) -> String {
    fn walk(nodes: &[crate::model::NodeData], id: &str, out: &mut String) {
        let Some(n) = nodes.iter().find(|x| x.id == id) else { return };
        if n.kind == crate::model::Kind::Svg {
            if let Some(s) = &n.svg {
                out.push_str(s);
            }
            return;
        }
        let tag = if n.tag.is_empty() || n.tag == "#text" { "span" } else { n.tag.as_str() };
        out.push('<');
        out.push_str(tag);
        for (k, v) in &n.attrs {
            out.push_str(&format!(" {k}=\"{}\"", esc_attr(v)));
        }
        if !n.style.is_empty() {
            let s = crate::css::to_style_attr(&n.style);
            out.push_str(&format!(" style=\"{}\"", esc_attr(&s)));
        }
        out.push('>');
        if VOID.contains(&tag) {
            return;
        }
        if n.kind == crate::model::Kind::Text {
            out.push_str(&esc_text(&crate::model::runs_text(&n.text)));
        } else {
            let mut kids: Vec<&crate::model::NodeData> = nodes.iter().filter(|x| x.parent.as_deref() == Some(id)).collect();
            kids.sort_by(|a, b| a.order.cmp(&b.order).then(a.id.cmp(&b.id)));
            for k in kids {
                walk(nodes, &k.id, out);
            }
        }
        out.push_str(&format!("</{tag}>"));
    }
    let mut out = String::new();
    walk(nodes, root_id, &mut out);
    out
}

/// Produces a clean line-by-line unified diff between `old` and `new` for Sync-to-Code previews.
pub fn unified_diff(old: &str, new: &str, path: &str) -> String {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    if a == b {
        return String::new();
    }
    // LCS table for crisp, accurate line diffs (bounded for typical component files).
    let (m, n) = (a.len(), b.len());
    if m * n > 250_000 {
        let mut out = format!("--- a/{path}\n+++ b/{path}\n");
        for l in &a {
            out.push_str(&format!("-{l}\n"));
        }
        for l in &b {
            out.push_str(&format!("+{l}\n"));
        }
        return out;
    }
    let mut dp = vec![vec![0u32; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut ops: Vec<(char, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m && j < n {
        if a[i] == b[j] {
            ops.push((' ', a[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            ops.push(('-', a[i]));
            i += 1;
        } else {
            ops.push(('+', b[j]));
            j += 1;
        }
    }
    while i < m {
        ops.push(('-', a[i]));
        i += 1;
    }
    while j < n {
        ops.push(('+', b[j]));
        j += 1;
    }
    let mut out = format!("--- a/{path}\n+++ b/{path}\n");
    for (k, line) in ops {
        out.push(k);
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tw(style: &str) -> (Vec<String>, Vec<(String, String)>) {
        to_tailwind(&split(style))
    }

    #[test]
    fn classes_for_common_styles() {
        let (c, r) = tw("display: flex; flex-direction: column; gap: 16px; padding: 24px 32px; align-items: center; background: var(--color-brand); color: #fff; border-radius: 12px; font-size: 18px; font-weight: 600; width: 100%; margin: 0 auto");
        assert_eq!(c, vec!["flex", "flex-col", "items-center", "gap-4", "py-6", "px-8", "mx-auto", "w-full", "text-[18px]", "font-semibold", "text-[#fff]", "bg-brand", "rounded-[12px]"]);
        assert!(r.is_empty(), "{r:?}");
        let (c, r) = tw("padding: 7px; background: linear-gradient(red, blue), url(x.png); --b-scrim: 0; opacity: 0.85");
        assert_eq!(c, vec!["p-[7px]", "opacity-85"]);
        assert_eq!(r.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), vec!["background", "--b-scrim"]);
        let (c, _) = tw("margin-top: -8px; border-radius: var(--radius-card); background-color: var(--accent)");
        assert_eq!(c, vec!["-mt-2", "bg-(--accent)", "rounded-card"]);
    }

    #[test]
    fn html_jsx_and_tailwind_output() {
        let html = r#"<div data-b-id="f1" data-b-frame="" style="position: absolute; left: 40px; top: 10px; display: flex; gap: 8px"><h1 data-b-id="a" style="font-size: 32px">Hello <b>there</b></h1><img data-b-id="i" src="beryl-asset:x.png" alt=""><svg data-b-id="s" viewBox="0 0 10 10" stroke-width="2"><path d="M0 0"></path></svg><p data-b-id="p" style="color: var(--ink)">a {b}</p></div>"#;
        let h = generate(html, Format::Html, None, None);
        assert!(h.starts_with("<div style=\"display: flex; gap: 8px\">\n  <h1 style=\"font-size: 32px\">Hello <b>there</b></h1>\n  <img src=\"beryl-asset:x.png\" alt=\"\">"), "{h}");
        assert!(!h.contains("data-b-"));
        let j = generate(html, Format::Jsx, Some("hero card"), None);
        assert!(j.starts_with("export function HeroCard() {\n  return (\n    <div style={{ display: \"flex\", gap: \"8px\" }}>"), "{j}");
        assert!(j.contains("<svg viewBox=\"0 0 10 10\" strokeWidth=\"2\">"), "{j}");
        assert!(j.contains("<p style={{ color: \"var(--ink)\" }}>{\"a {b}\"}</p>"), "{j}");
        assert!(j.contains("<img src=\"beryl-asset:x.png\" alt=\"\" />"));
        let t = generate(html, Format::Tailwind, Some("Hero"), None);
        assert!(t.contains("<div className=\"flex gap-2\">"), "{t}");
        assert!(t.contains("<h1 className=\"text-[32px]\">Hello <b>there</b></h1>"), "{t}");
        assert!(t.contains("<p className=\"text-(--ink)\">"), "{t}");
        // A connector is an SVG with only a pixel size: Tailwind still differs from JSX.
        let line = r#"<svg data-b-id="c" width="104" height="16" viewBox="0 0 104 16"><path d="M8 8 L104 8"></path></svg>"#;
        let (lj, lt) = (generate(line, Format::Jsx, Some("Start Ok"), None), generate(line, Format::Tailwind, Some("Start Ok"), None));
        assert!(lj.contains("<svg width=\"104\" height=\"16\""), "{lj}");
        assert!(lt.contains("<svg viewBox=\"0 0 104 16\" className=\"w-26 h-4\">"), "{lt}");
        assert_ne!(lj, lt);
        // A frame keeps its canvas size; one background colour wins.
        let f = generate(r#"<div style="background-color: #fff; background: #fafafa"><p style="position: absolute; left: 8px">x</p></div>"#, Format::Tailwind, Some("F"), Some((632.0, 180.0)));
        assert!(f.contains("<div className=\"relative w-[632px] h-45 bg-[#fafafa]\">"), "{f}");
        // Computed longhands come out as shorthand classes.
        let c = generate(r#"<div style="row-gap: 16px; column-gap: 16px; border-top-width: 1px; border-right-width: 1px; border-bottom-width: 1px; border-left-width: 1px; border-top-style: solid; border-right-style: solid; border-bottom-style: solid; border-left-style: solid; border-top-left-radius: 14px; border-top-right-radius: 14px; border-bottom-right-radius: 14px; border-bottom-left-radius: 14px">x</div>"#, Format::Tailwind, None, None);
        assert!(c.contains("className=\"gap-4 rounded-[14px] border\""), "{c}");
    }

    #[test]
    fn generates_real_component_code_with_props_variants_slots_and_instance_usage() {
        use crate::components::{Component, Delta, PropDef, PropKind, Variant};
        use crate::model::{Kind, NodeData};
        use crate::ops::text_runs;

        let mut n1 = NodeData::new("m1", Kind::El, "div");
        n1.name = Some("Plant Card".into());
        n1.style = vec![("display".into(), "flex".into()), ("flex-direction".into(), "column".into()), ("padding".into(), "16px".into())];
        n1.link = vec![("component".into(), "c_plant".into())];

        let mut n2 = NodeData::new("m_title", Kind::Text, "h3");
        n2.parent = Some("m1".into());
        n2.order = "a".into();
        n2.text = text_runs("Tomato");

        let mut n3 = NodeData::new("m_loc", Kind::Text, "span");
        n3.parent = Some("m1".into());
        n3.order = "b".into();
        n3.text = text_runs("London");

        let mut n4 = NodeData::new("m_slot", Kind::El, "div");
        n4.parent = Some("m1".into());
        n4.order = "c".into();
        n4.link = vec![("slot".into(), "actions".into())];

        let main_nodes = vec![n1, n2, n3, n4];
        let comp = Component {
            id: "c_plant".into(),
            name: "Plant Card".into(),
            page: "p1".into(),
            main: "m1".into(),
            description: None,
            props: vec![
                PropDef { name: "Variant".into(), kind: PropKind::Variant, default: "card".into(), options: vec!["card".into(), "tile".into()], targets: vec![] },
                PropDef { name: "Title".into(), kind: PropKind::Text, default: "Tomato".into(), options: vec![], targets: vec!["m_title".into()] },
                PropDef { name: "Show location".into(), kind: PropKind::Boolean, default: "true".into(), options: vec![], targets: vec!["m_loc".into()] },
            ],
            variants: vec![Variant {
                when: vec![("Variant".into(), "tile".into())],
                deltas: vec![Delta { node: "m1".into(), styles: vec![("padding".into(), "12px".into())], text: None, hidden: None }],
            }],
            states: vec![],
            behaviour: None,
            code: Some(crate::components::CodeRef { path: "src/components/PlantCard.tsx".into(), export: "PlantCard".into(), props: vec![] }),
            library: None,
            updated: 0,
            by: None,
        };
        let code = generate_component(&comp, &main_nodes, Format::Tailwind);
        assert!(code.contains("export interface PlantCardProps"), "{code}");
        assert!(code.contains("variant?: \"card\" | \"tile\";"), "{code}");
        assert!(code.contains("title?: string;"), "{code}");
        assert!(code.contains("showLocation?: boolean;"), "{code}");
        assert!(code.contains("actions?: React.ReactNode;"), "{code}");
        assert!(code.contains("const isTile = variant === \"tile\";"), "{code}");
        assert!(code.contains("{showLocation && ("), "{code}");
        assert!(code.contains("{title}"), "{code}");
        assert!(code.contains("{actions}"), "{code}");

        let mut inst_root = NodeData::new("i1", Kind::El, "div");
        inst_root.link = vec![
            ("instance".into(), "c_plant".into()),
            ("prop:Variant".into(), "tile".into()),
            ("prop:Title".into(), "Mint".into()),
            ("prop:Show location".into(), "false".into()),
        ];
        let inst_nodes = vec![inst_root];
        let usage = generate_instance_usage(&comp, &inst_nodes, Format::Tailwind, &|_| None);
        assert!(usage.contains("import { PlantCard } from \"./src/components/PlantCard\""), "{usage}");
        assert!(usage.contains("<PlantCard"), "{usage}");
        assert!(usage.contains("variant=\"tile\""), "{usage}");
        assert!(usage.contains("title=\"Mint\""), "{usage}");
        assert!(usage.contains("showLocation={false}"), "{usage}");

        let diff = unified_diff("const a = 1;\nconst b = 2;\n", "const a = 1;\nconst isTile = true;\nconst b = 2;\n", "PlantCard.tsx");
        assert!(diff.contains("+const isTile = true;"), "{diff}");
    }

    /// Figma-style property names ("Style", "Class name", "default"), two variant props sharing a
    /// value, and a swap: the code still declares every name once, never shadows `style` or
    /// `className`, and the instance usage uses the definition's names and the swapped-in name.
    #[test]
    fn component_identifiers_never_clash() {
        use crate::components::{Component, Delta, PropDef, PropKind, Variant};
        use crate::model::{Kind, NodeData};

        let mut root = NodeData::new("m1", Kind::El, "div");
        root.style = vec![("display".into(), "flex".into())];
        let mut slot = NodeData::new("m_kids", Kind::El, "div");
        slot.parent = Some("m1".into());
        slot.order = "a".into();
        slot.link = vec![("slot".into(), "content".into())];
        let mut icon = NodeData::new("m_icon", Kind::El, "span");
        icon.parent = Some("m1".into());
        icon.order = "b".into();
        let prop = |name: &str, kind, default: &str, options: &[&str], targets: &[&str]| PropDef {
            name: name.into(),
            kind,
            default: default.into(),
            options: options.iter().map(|s| (*s).to_owned()).collect(),
            targets: targets.iter().map(|s| (*s).to_owned()).collect(),
        };
        let when = |k: &str, v: &str| Variant {
            when: vec![(k.into(), v.into())],
            deltas: vec![Delta { node: "m1".into(), styles: vec![("gap".into(), "4px".into())], text: None, hidden: None }],
        };
        let comp = Component {
            id: "c1".into(),
            name: "Button".into(),
            page: "p1".into(),
            main: "m1".into(),
            description: None,
            props: vec![
                prop("Style", PropKind::Variant, "filled", &["filled", "outline"], &[]),
                prop("Size", PropKind::Variant, "sm", &["sm", "lg"], &[]),
                prop("Density", PropKind::Variant, "sm", &["sm", "lg"], &[]),
                prop("Class name", PropKind::Text, "x", &[], &[]),
                prop("default", PropKind::Boolean, "true", &[], &[]),
                prop("Is Sm", PropKind::Boolean, "true", &[], &[]),
                prop("Icon", PropKind::Swap, "", &[], &["m_icon"]),
                prop("Dot size", PropKind::Number, "12", &["0", "40", "1", "px"], &[]),
                prop("Ink", PropKind::Color, "#111111", &[], &[]),
            ],
            variants: vec![when("Size", "sm"), when("Density", "sm")],
            states: vec![],
            behaviour: None,
            code: None,
            library: None,
            updated: 0,
            by: None,
        };
        let code = generate_component(&comp, &[root, slot, icon], Format::Jsx);
        assert!(code.contains("  styleValue?: \"filled\" | \"outline\";"), "{code}");
        assert!(code.contains("  style?: React.CSSProperties;"), "{code}");
        assert!(code.contains("  classNameValue?: string;"), "{code}");
        assert!(code.contains("  defaultValue = true,"), "{code}");
        assert!(code.contains("  children?: React.ReactNode;"), "content slot is JSX children: {code}");
        // Every declared name appears once in the props interface.
        let iface: Vec<&str> = code.lines().take_while(|l| !l.starts_with("export function")).filter_map(|l| l.trim().split(['?', ':']).next()).filter(|n| !n.is_empty() && !n.contains(' ')).collect();
        let mut seen = std::collections::HashSet::new();
        assert!(iface.iter().all(|n| seen.insert(*n)), "duplicate prop names: {iface:?}\n{code}");
        // Two predicates for "sm" on different props, and a boolean prop already named isSm.
        let preds: Vec<&str> = code.lines().filter_map(|l| l.trim().strip_prefix("const ")).map(|l| l.split(' ').next().unwrap_or("")).collect();
        assert_eq!(preds.len(), 2, "{code}");
        assert!(preds.iter().all(|p| *p != "isSm"), "isSm is the boolean prop: {preds:?}");
        assert_ne!(preds[0], preds[1]);

        let mut inst = NodeData::new("i1", Kind::El, "div");
        inst.link = vec![("instance".into(), "c1".into()), ("prop:Style".into(), "outline".into()), ("prop:Icon".into(), "c_star".into())];
        let names = |id: &str| (id == "c_star").then(|| "Star icon".to_owned());
        let usage = generate_instance_usage(&comp, &[inst], Format::Jsx, &names);
        assert!(usage.contains("styleValue=\"outline\""), "{usage}");
        assert!(usage.contains("dotSize={12}") && usage.contains("ink=\"#111111\""), "{usage}");
        assert!(code.contains("dotSize?: number;") && code.contains("\"--dot-size\": `${dotSize}px`") && code.contains("\"--ink\": ink"), "{code}");
        assert!(usage.contains("icon={<StarIcon />}"), "{usage}");
        assert!(!usage.contains(" style=\"outline\""), "{usage}");
    }
}
