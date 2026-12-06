// SPDX-License-Identifier: AGPL-3.0-only
//! Tailwind classes compiled to inline declarations on write (BUILD §5). Frames store inline CSS
//! only, so every class either becomes declarations or is reported in `dropped`. Values come from
//! Tailwind v4's default theme (assets/tailwind-theme.css, MIT, Tailwind Labs), resolved to
//! concrete values so a frame never depends on a stylesheet.
//!
//! Variants (`hover:`, `md:`, `dark:`…) have no inline form and are reported. Arbitrary values
//! (`w-[320px]`, `bg-[#0a0a0a]`, `[mask-type:alpha]`) compile like any other.

use std::collections::HashMap;
use std::sync::OnceLock;

const THEME_CSS: &str = include_str!("../assets/tailwind-theme.css");

fn theme() -> &'static HashMap<String, String> {
    static THEME: OnceLock<HashMap<String, String>> = OnceLock::new();
    THEME.get_or_init(|| {
        let mut css = String::with_capacity(THEME_CSS.len());
        let mut rest = THEME_CSS;
        while let Some(i) = rest.find("/*") {
            css.push_str(&rest[..i]);
            rest = rest[i..].find("*/").map_or("", |j| &rest[i + j + 2..]);
        }
        css.push_str(rest);
        let mut map = HashMap::new();
        for piece in css.split([';', '{', '}']) {
            let piece = piece.trim();
            if let Some(body) = piece.strip_prefix("--")
                && let Some((name, value)) = body.split_once(':')
            {
                let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
                map.insert(name.trim().to_owned(), value);
            }
        }
        map
    })
}

fn var(name: &str) -> Option<String> {
    theme().get(name).cloned()
}

fn num(x: f64) -> String {
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// `[a_b]` → `a b`.
fn arbitrary(v: &str) -> Option<String> {
    v.strip_prefix('[').and_then(|v| v.strip_suffix(']')).map(|v| v.replace('_', " "))
}

/// The spacing scale: `4` → `1rem`, `px` → `1px`, `1/2` → `50%`, `[13px]` → `13px`.
fn spacing(v: &str) -> Option<String> {
    if let Some(a) = arbitrary(v) {
        return Some(a);
    }
    match v {
        "0" => return Some("0".into()),
        "px" => return Some("1px".into()),
        "auto" => return Some("auto".into()),
        "full" => return Some("100%".into()),
        _ => {}
    }
    if let Some((a, b)) = v.split_once('/') {
        let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
        return (b != 0.0).then(|| format!("{}%", num(a / b * 100.0)));
    }
    let n: f64 = v.parse().ok()?;
    ((n * 4.0).fract() == 0.0).then(|| format!("{}rem", num(n * 0.25)))
}

fn size(v: &str, axis: char) -> Option<String> {
    match v {
        "screen" => Some(if axis == 'w' { "100vw" } else { "100vh" }.into()),
        "svh" | "lvh" | "dvh" => Some(format!("100{v}")),
        "svw" | "lvw" | "dvw" => Some(format!("100{v}")),
        "min" | "max" | "fit" => Some(format!("{v}-content")),
        "prose" => Some("65ch".into()),
        _ => var(&format!("container-{v}")).or_else(|| spacing(v)),
    }
}

fn color(v: &str) -> Option<String> {
    let (base, alpha) = match v.rsplit_once('/') {
        Some((b, a)) if !v.starts_with('[') || v.ends_with(']') && b.ends_with(']') => (b, Some(a)),
        _ => (v, None),
    };
    let c = match base {
        "transparent" => "transparent".to_owned(),
        "current" => "currentColor".to_owned(),
        "inherit" => "inherit".to_owned(),
        _ => match arbitrary(base) {
            Some(a) => a,
            None => var(&format!("color-{base}"))?,
        },
    };
    match alpha {
        None => Some(c),
        Some(a) => {
            let pct = arbitrary(a).or_else(|| a.parse::<f64>().ok().map(|n| format!("{}%", num(n))))?;
            Some(format!("color-mix(in oklab, {c} {pct}, transparent)"))
        }
    }
}

fn looks_like_color(v: &str) -> bool {
    color(v).is_some() && (!v.starts_with('[') || {
        let inner = &v[1..v.len().saturating_sub(1)];
        inner.starts_with('#') || inner.starts_with("rgb") || inner.starts_with("hsl") || inner.starts_with("oklch")
            || inner.starts_with("color(") || inner.starts_with("var(--color")
    })
}

type Decls = Vec<(&'static str, String)>;

fn one(p: &'static str, v: impl Into<String>) -> Option<Decls> {
    Some(vec![(p, v.into())])
}

fn sides(prefix: &str, rest: &str, prop: &'static str, value: String) -> Option<Decls> {
    let _ = rest;
    let (a, b): (&'static str, Option<&'static str>) = match (prop, prefix) {
        ("padding", "p") => ("padding", None),
        ("padding", "px") => ("padding-left", Some("padding-right")),
        ("padding", "py") => ("padding-top", Some("padding-bottom")),
        ("padding", "pt") => ("padding-top", None),
        ("padding", "pr") => ("padding-right", None),
        ("padding", "pb") => ("padding-bottom", None),
        ("padding", "pl") => ("padding-left", None),
        ("padding", "ps") => ("padding-inline-start", None),
        ("padding", "pe") => ("padding-inline-end", None),
        ("margin", "m") => ("margin", None),
        ("margin", "mx") => ("margin-left", Some("margin-right")),
        ("margin", "my") => ("margin-top", Some("margin-bottom")),
        ("margin", "mt") => ("margin-top", None),
        ("margin", "mr") => ("margin-right", None),
        ("margin", "mb") => ("margin-bottom", None),
        ("margin", "ml") => ("margin-left", None),
        ("margin", "ms") => ("margin-inline-start", None),
        ("margin", "me") => ("margin-inline-end", None),
        _ => return None,
    };
    let mut d = vec![(a, value.clone())];
    if let Some(b) = b {
        d.push((b, value));
    }
    Some(d)
}

fn negate(v: String) -> String {
    if v == "0" { v } else { format!("calc({v} * -1)") }
}

fn radius(v: &str) -> Option<String> {
    match v {
        "" => var("radius-sm").or(Some("0.25rem".into())),
        "none" => Some("0".into()),
        "full" => Some("calc(infinity * 1px)".into()),
        _ => arbitrary(v).or_else(|| var(&format!("radius-{v}"))),
    }
}

fn border_width(v: &str) -> Option<String> {
    match v {
        "" => Some("1px".into()),
        _ => arbitrary(v).or_else(|| v.parse::<u32>().ok().map(|n| format!("{n}px"))),
    }
}

const ALIGN: &[(&str, &str)] = &[
    ("start", "flex-start"),
    ("end", "flex-end"),
    ("center", "center"),
    ("between", "space-between"),
    ("around", "space-around"),
    ("evenly", "space-evenly"),
    ("stretch", "stretch"),
    ("baseline", "baseline"),
    ("normal", "normal"),
];

fn align(v: &str) -> Option<String> {
    ALIGN.iter().find(|(k, _)| *k == v).map(|(_, v)| (*v).to_owned())
}

/// One class → declarations, or `None` when Beryl does not know it.
fn utility(class: &str) -> Option<Decls> {
    let (neg, c) = match class.strip_prefix('-') {
        Some(c) => (true, c),
        None => (false, class),
    };
    // `[property:value]`
    if let Some(inner) = arbitrary(c).filter(|_| !neg) {
        let (p, v) = inner.split_once(':')?;
        let p = leak(p.trim().to_owned());
        return one(p, v.trim());
    }
    let simple: Option<Decls> = match c {
        "block" | "inline-block" | "inline" | "flex" | "inline-flex" | "grid" | "inline-grid" | "contents"
        | "table" | "flow-root" | "list-item" => one("display", c),
        "hidden" => one("display", "none"),
        "static" | "relative" | "absolute" | "fixed" | "sticky" => one("position", c),
        "flex-row" => one("flex-direction", "row"),
        "flex-row-reverse" => one("flex-direction", "row-reverse"),
        "flex-col" => one("flex-direction", "column"),
        "flex-col-reverse" => one("flex-direction", "column-reverse"),
        "flex-wrap" => one("flex-wrap", "wrap"),
        "flex-nowrap" => one("flex-wrap", "nowrap"),
        "flex-wrap-reverse" => one("flex-wrap", "wrap-reverse"),
        "flex-1" => one("flex", "1 1 0%"),
        "flex-auto" => one("flex", "1 1 auto"),
        "flex-initial" => one("flex", "0 1 auto"),
        "flex-none" => one("flex", "none"),
        "grow" => one("flex-grow", "1"),
        "grow-0" => one("flex-grow", "0"),
        "shrink" => one("flex-shrink", "1"),
        "shrink-0" => one("flex-shrink", "0"),
        "italic" => one("font-style", "italic"),
        "not-italic" => one("font-style", "normal"),
        "underline" => one("text-decoration-line", "underline"),
        "line-through" => one("text-decoration-line", "line-through"),
        "no-underline" => one("text-decoration-line", "none"),
        "uppercase" | "lowercase" | "capitalize" => one("text-transform", c),
        "normal-case" => one("text-transform", "none"),
        "truncate" => Some(vec![
            ("overflow", "hidden".into()),
            ("text-overflow", "ellipsis".into()),
            ("white-space", "nowrap".into()),
        ]),
        "antialiased" => Some(vec![
            ("-webkit-font-smoothing", "antialiased".into()),
            ("-moz-osx-font-smoothing", "grayscale".into()),
        ]),
        "tabular-nums" => one("font-variant-numeric", "tabular-nums"),
        "border" => one("border-width", "1px"),
        "rounded" => one("border-radius", radius("")?),
        "shadow" => one("box-shadow", var("shadow-sm")?),
        "shadow-none" => one("box-shadow", "0 0 #0000"),
        "outline-none" => Some(vec![("outline", "2px solid transparent".into()), ("outline-offset", "2px".into())]),
        "isolate" => one("isolation", "isolate"),
        "visible" => one("visibility", "visible"),
        "invisible" => one("visibility", "hidden"),
        "sr-only" => Some(vec![
            ("position", "absolute".into()),
            ("width", "1px".into()),
            ("height", "1px".into()),
            ("padding", "0".into()),
            ("margin", "-1px".into()),
            ("overflow", "hidden".into()),
            ("clip-path", "inset(50%)".into()),
            ("white-space", "nowrap".into()),
            ("border-width", "0".into()),
        ]),
        "break-words" => one("overflow-wrap", "break-word"),
        "break-all" => one("word-break", "break-all"),
        "text-balance" | "text-pretty" | "text-wrap" | "text-nowrap" => one("text-wrap", &c[5..]),
        "aspect-square" => one("aspect-ratio", "1 / 1"),
        "aspect-video" => one("aspect-ratio", "16 / 9"),
        "aspect-auto" => one("aspect-ratio", "auto"),
        "mx-auto" => Some(vec![("margin-left", "auto".into()), ("margin-right", "auto".into())]),
        "object-cover" | "object-contain" | "object-fill" | "object-none" | "object-scale-down" => {
            one("object-fit", &c[7..])
        }
        "object-center" => one("object-position", "center"),
        "list-none" => one("list-style-type", "none"),
        "list-disc" => one("list-style-type", "disc"),
        "list-decimal" => one("list-style-type", "decimal"),
        "pointer-events-none" => one("pointer-events", "none"),
        "select-none" => one("user-select", "none"),
        "resize-none" => one("resize", "none"),
        "box-border" => one("box-sizing", "border-box"),
        "box-content" => one("box-sizing", "content-box"),
        "transition" => Some(vec![
            ("transition-property", "color, background-color, border-color, outline-color, text-decoration-color, fill, stroke, opacity, box-shadow, transform, translate, scale, rotate, filter, backdrop-filter".into()),
            ("transition-timing-function", "cubic-bezier(0.4, 0, 0.2, 1)".into()),
            ("transition-duration", "150ms".into()),
        ]),
        "cursor-pointer" => one("cursor", "pointer"),
        "cursor-default" => one("cursor", "default"),
        _ => None,
    };
    if let Some(d) = simple {
        return if neg { None } else { Some(d) };
    }

    let (prefix, rest) = c.split_once('-')?;
    // Two-part prefixes first.
    let two = |p: &str| c.strip_prefix(p);
    if let Some(v) = two("min-w-") {
        return one("min-width", size(v, 'w')?);
    }
    if let Some(v) = two("min-h-") {
        return one("min-height", size(v, 'h')?);
    }
    if let Some(v) = two("max-w-") {
        return one("max-width", if v == "none" { "none".into() } else { size(v, 'w')? });
    }
    if let Some(v) = two("max-h-") {
        return one("max-height", if v == "none" { "none".into() } else { size(v, 'h')? });
    }
    if let Some(v) = two("gap-x-") {
        return one("column-gap", spacing(v)?);
    }
    if let Some(v) = two("gap-y-") {
        return one("row-gap", spacing(v)?);
    }
    if let Some(v) = two("space-x-").or_else(|| two("space-y-")) {
        // Space utilities style children; Beryl writes the equivalent gap on flex/grid parents.
        return one(if c.starts_with("space-x") { "column-gap" } else { "row-gap" }, spacing(v)?);
    }
    if let Some(v) = two("grid-cols-") {
        return one(
            "grid-template-columns",
            match v {
                "none" => "none".into(),
                "subgrid" => "subgrid".into(),
                _ => arbitrary(v).or_else(|| v.parse::<u32>().ok().map(|n| format!("repeat({n}, minmax(0, 1fr))")))?,
            },
        );
    }
    if let Some(v) = two("grid-rows-") {
        return one(
            "grid-template-rows",
            arbitrary(v).or_else(|| v.parse::<u32>().ok().map(|n| format!("repeat({n}, minmax(0, 1fr))")))?,
        );
    }
    if let Some(v) = two("col-span-") {
        return one(
            "grid-column",
            if v == "full" { "1 / -1".into() } else { format!("span {} / span {}", v.parse::<u32>().ok()?, v) },
        );
    }
    if let Some(v) = two("row-span-") {
        return one("grid-row", format!("span {} / span {}", v.parse::<u32>().ok()?, v));
    }
    if let Some(v) = two("justify-items-") {
        return one("justify-items", align(v)?);
    }
    if let Some(v) = two("justify-self-") {
        return one("justify-self", align(v).or_else(|| (v == "auto").then(|| "auto".into()))?);
    }
    if let Some(v) = two("place-items-") {
        return one("place-items", align(v)?);
    }
    if let Some(v) = two("place-content-") {
        return one("place-content", align(v)?);
    }
    if let Some(v) = two("rounded-") {
        let (props, r): (&[&'static str], &str) = match v.split_once('-') {
            Some(("t", r)) => (&["border-top-left-radius", "border-top-right-radius"], r),
            Some(("b", r)) => (&["border-bottom-left-radius", "border-bottom-right-radius"], r),
            Some(("l", r)) => (&["border-top-left-radius", "border-bottom-left-radius"], r),
            Some(("r", r)) => (&["border-top-right-radius", "border-bottom-right-radius"], r),
            Some(("tl", r)) => (&["border-top-left-radius"], r),
            Some(("tr", r)) => (&["border-top-right-radius"], r),
            Some(("bl", r)) => (&["border-bottom-left-radius"], r),
            Some(("br", r)) => (&["border-bottom-right-radius"], r),
            _ => match v {
                "t" | "b" | "l" | "r" | "tl" | "tr" | "bl" | "br" => return utility(&format!("rounded-{v}-sm")),
                _ => (&["border-radius"], v),
            },
        };
        let r = radius(r)?;
        return Some(props.iter().map(|p| (*p, r.clone())).collect());
    }
    if let Some(v) = two("inset-x-") {
        let v = spacing(v)?;
        let v = if neg { negate(v) } else { v };
        return Some(vec![("left", v.clone()), ("right", v)]);
    }
    if let Some(v) = two("inset-y-") {
        let v = spacing(v)?;
        let v = if neg { negate(v) } else { v };
        return Some(vec![("top", v.clone()), ("bottom", v)]);
    }
    if let Some(v) = two("border-") {
        let (side, v): (Option<&[&'static str]>, &str) = match v.split_once('-') {
            Some(("t", r)) => (Some(&["border-top"]), r),
            Some(("b", r)) => (Some(&["border-bottom"]), r),
            Some(("l", r)) => (Some(&["border-left"]), r),
            Some(("r", r)) => (Some(&["border-right"]), r),
            Some(("x", r)) => (Some(&["border-left", "border-right"]), r),
            Some(("y", r)) => (Some(&["border-top", "border-bottom"]), r),
            _ => match v {
                "t" => (Some(&["border-top"]), ""),
                "b" => (Some(&["border-bottom"]), ""),
                "l" => (Some(&["border-left"]), ""),
                "r" => (Some(&["border-right"]), ""),
                "x" => (Some(&["border-left", "border-right"]), ""),
                "y" => (Some(&["border-top", "border-bottom"]), ""),
                _ => (None, v),
            },
        };
        let sides: &[&'static str] = side.unwrap_or(&["border"]);
        if matches!(v, "solid" | "dashed" | "dotted" | "double" | "none" | "hidden") && side.is_none() {
            return one("border-style", v);
        }
        if let Some(w) = border_width(v).filter(|_| !looks_like_color(v)) {
            return Some(
                sides.iter().map(|s| (leak(format!("{s}-width")), w.clone())).collect(),
            );
        }
        let col = color(v)?;
        return Some(sides.iter().map(|s| (leak(format!("{s}-color")), col.clone())).collect());
    }
    if let Some(v) = two("text-") {
        if let Some(a) = ["left", "center", "right", "justify", "start", "end"].iter().find(|a| **a == v) {
            return one("text-align", *a);
        }
        let (sz, lh) = match v.split_once('/') {
            Some((s, l)) if var(&format!("text-{s}")).is_some() => (s, Some(l)),
            _ => (v, None),
        };
        if let Some(fs) = var(&format!("text-{sz}")) {
            let line = match lh {
                Some(l) => spacing(l).or_else(|| var(&format!("leading-{l}")))?,
                None => var(&format!("text-{sz}--line-height"))?,
            };
            return Some(vec![("font-size", fs), ("line-height", line)]);
        }
        if let Some(a) = arbitrary(v)
            && (a.ends_with("px") || a.ends_with("rem") || a.ends_with("em") || a.starts_with("clamp("))
        {
            return one("font-size", a);
        }
        return one("color", color(v)?);
    }
    if let Some(v) = two("font-") {
        if let Some(w) = var(&format!("font-weight-{v}")) {
            return one("font-weight", w);
        }
        if let Some(f) = var(&format!("font-{v}")) {
            return one("font-family", f);
        }
        let a = arbitrary(v)?;
        return one(if a.chars().all(|c| c.is_ascii_digit()) { "font-weight" } else { "font-family" }, a);
    }
    if let Some(v) = two("bg-") {
        return match v {
            "cover" | "contain" | "auto" => one("background-size", v),
            "center" => one("background-position", "center"),
            "no-repeat" => one("background-repeat", "no-repeat"),
            "none" => one("background-image", "none"),
            _ => match arbitrary(v).filter(|a| a.starts_with("url(") || a.contains("gradient(")) {
                Some(img) => one("background-image", img),
                None => one("background-color", color(v)?),
            },
        };
    }
    if let Some(v) = two("shadow-") {
        return match var(&format!("shadow-{v}")) {
            Some(s) => one("box-shadow", s),
            None => one("box-shadow", arbitrary(v)?),
        };
    }

    let val = match prefix {
        "p" | "px" | "py" | "pt" | "pr" | "pb" | "pl" | "ps" | "pe" if !neg => {
            return sides(prefix, rest, "padding", spacing(rest)?);
        }
        "m" | "mx" | "my" | "mt" | "mr" | "mb" | "ml" | "ms" | "me" => {
            let v = spacing(rest)?;
            return sides(prefix, rest, "margin", if neg { negate(v) } else { v });
        }
        _ => None::<()>,
    };
    let _ = val;
    let neg_ok = |v: String| if neg { negate(v) } else { v };
    match prefix {
        "w" if !neg => one("width", size(rest, 'w')?),
        "h" if !neg => one("height", size(rest, 'h')?),
        "size" if !neg => {
            let v = size(rest, 'w')?;
            Some(vec![("width", v.clone()), ("height", v)])
        }
        "gap" if !neg => one("gap", spacing(rest)?),
        "basis" if !neg => one("flex-basis", size(rest, 'w')?),
        "top" | "left" | "right" | "bottom" | "inset" => {
            let p: &'static str = match prefix {
                "top" => "top",
                "left" => "left",
                "right" => "right",
                "bottom" => "bottom",
                _ => "inset",
            };
            one(p, neg_ok(spacing(rest)?))
        }
        "z" => one("z-index", if neg { format!("-{rest}") } else { arbitrary(rest).unwrap_or_else(|| rest.into()) }),
        "order" => one("order", rest.parse::<i32>().ok()?.to_string()),
        "opacity" if !neg => one("opacity", arbitrary(rest).or_else(|| rest.parse::<f64>().ok().map(|n| num(n / 100.0)))?),
        "leading" if !neg => one("line-height", var(&format!("leading-{rest}")).or_else(|| spacing(rest))?),
        "tracking" => one("letter-spacing", var(&format!("tracking-{rest}")).or_else(|| arbitrary(rest)).map(neg_ok)?),
        "items" if !neg => one("align-items", align(rest)?),
        "justify" if !neg => one("justify-content", align(rest)?),
        "self" if !neg => one("align-self", if rest == "auto" { "auto".into() } else { align(rest)? }),
        "content" if !neg => one("align-content", align(rest)?),
        "overflow" if !neg => match rest.split_once('-') {
            Some(("x", v)) => one("overflow-x", v),
            Some(("y", v)) => one("overflow-y", v),
            _ => one("overflow", rest),
        },
        "whitespace" if !neg => one("white-space", rest),
        "fill" if !neg => one("fill", color(rest)?),
        "stroke" if !neg => match rest.parse::<u32>() {
            Ok(n) => one("stroke-width", n.to_string()),
            Err(_) => one("stroke", color(rest)?),
        },
        "outline" if !neg => match border_width(rest) {
            Some(w) if !looks_like_color(rest) => Some(vec![("outline-style", "solid".into()), ("outline-width", w)]),
            _ => one("outline-color", color(rest)?),
        },
        "ring" if !neg => {
            let w = border_width(rest).filter(|_| !looks_like_color(rest)).unwrap_or_else(|| "1px".into());
            let col = if looks_like_color(rest) { color(rest)? } else { "currentColor".into() };
            one("box-shadow", format!("0 0 0 {w} {col}"))
        }
        "blur" if !neg => one("filter", format!("blur({})", var(&format!("blur-{rest}")).or_else(|| arbitrary(rest))?)),
        "backdrop" if !neg => {
            let v = rest.strip_prefix("blur-")?;
            one("backdrop-filter", format!("blur({})", var(&format!("blur-{v}")).or_else(|| arbitrary(v))?))
        }
        "duration" if !neg => one("transition-duration", format!("{}ms", rest.parse::<u32>().ok()?)),
        "ease" if !neg => one("transition-timing-function", var(&format!("ease-{rest}")).or_else(|| (rest == "linear").then(|| "linear".into()))?),
        "translate" => match rest.split_once('-') {
            Some(("x", v)) => one("translate", format!("{} 0", neg_ok(spacing(v)?))),
            Some(("y", v)) => one("translate", format!("0 {}", neg_ok(spacing(v)?))),
            _ => None,
        },
        "rotate" => one("rotate", format!("{}{}deg", if neg { "-" } else { "" }, rest.parse::<u32>().ok()?)),
        "scale" if !neg => one("scale", num(rest.parse::<f64>().ok()? / 100.0)),
        "line" if !neg && rest.starts_with("clamp-") => {
            let n = rest["clamp-".len()..].parse::<u32>().ok()?;
            Some(vec![
                ("overflow", "hidden".into()),
                ("display", "-webkit-box".into()),
                ("-webkit-box-orient", "vertical".into()),
                ("-webkit-line-clamp", n.to_string()),
            ])
        }
        "decoration" if !neg => one("text-decoration-color", color(rest)?),
        "accent" if !neg => one("accent-color", color(rest)?),
        "caret" if !neg => one("caret-color", color(rest)?),
        "columns" if !neg => one("columns", rest),
        _ => None,
    }
}

fn leak(s: String) -> &'static str {
    // Property names come from a small fixed set (border sides × width/color); interning them
    // once keeps the hot path allocation-free.
    static NAMES: OnceLock<std::sync::Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut map = NAMES.get_or_init(Default::default).lock().expect("name intern lock");
    if let Some(n) = map.get(&s) {
        return n;
    }
    let n: &'static str = Box::leak(s.clone().into_boxed_str());
    map.insert(s, n);
    n
}

/// The result of compiling a class list.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Compiled {
    pub decls: Vec<(String, String)>,
    /// Classes with a variant (`hover:`, `md:`…): no inline form.
    pub variants: Vec<String>,
    /// Classes Beryl does not know.
    pub unknown: Vec<String>,
}

/// Compiles classes in order; later classes win, as written order is how agents mean them.
pub fn compile(classes: &[&str]) -> Compiled {
    let mut out = Compiled::default();
    for &class in classes {
        if class.is_empty() {
            continue;
        }
        let in_brackets = class.find('[').is_some_and(|b| class.find(':').is_some_and(|c| c > b));
        if class.contains(':') && !in_brackets {
            out.variants.push(class.to_owned());
            continue;
        }
        let (class_body, important) = match class.strip_suffix('!').or_else(|| class.strip_prefix('!')) {
            Some(c) => (c, true),
            None => (class, false),
        };
        let _ = important;
        match utility(class_body) {
            Some(decls) => {
                for (p, v) in decls {
                    crate::css::set_decl(&mut out.decls, p.to_owned(), v);
                }
            }
            None => out.unknown.push(class.to_owned()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn css(classes: &str) -> String {
        let list: Vec<&str> = classes.split_whitespace().collect();
        let c = compile(&list);
        assert!(c.unknown.is_empty(), "unknown: {:?}", c.unknown);
        crate::css::to_style_attr(&c.decls)
    }

    #[test]
    fn layout_and_spacing() {
        assert_eq!(css("flex items-center justify-between gap-4"), "display: flex; align-items: center; justify-content: space-between; gap: 1rem");
        assert_eq!(css("px-6 py-2.5"), "padding-left: 1.5rem; padding-right: 1.5rem; padding-top: 0.625rem; padding-bottom: 0.625rem");
        assert_eq!(css("-mt-2"), "margin-top: calc(0.5rem * -1)");
        assert_eq!(css("w-1/2 h-px max-w-md"), "width: 50%; height: 1px; max-width: 28rem");
        assert_eq!(css("w-[320px]"), "width: 320px");
        assert_eq!(css("grid grid-cols-3"), "display: grid; grid-template-columns: repeat(3, minmax(0, 1fr))");
    }

    #[test]
    fn type_and_colour() {
        assert_eq!(css("text-sm"), "font-size: 0.875rem; line-height: calc(1.25 / 0.875)");
        assert_eq!(css("font-semibold tracking-tight"), "font-weight: 600; letter-spacing: -0.025em");
        assert!(css("text-slate-900").starts_with("color: oklch("));
        assert_eq!(css("bg-[#0a0a0a]"), "background-color: #0a0a0a");
        assert!(css("bg-black/50").contains("color-mix(in oklab, #000 50%, transparent)"));
        assert_eq!(css("text-[15px]"), "font-size: 15px");
    }

    #[test]
    fn borders_radius_shadow() {
        assert_eq!(css("border"), "border-width: 1px");
        assert_eq!(css("border-2"), "border-width: 2px");
        assert!(css("border-zinc-200").starts_with("border-color: oklch("));
        assert!(css("border-b border-zinc-200").starts_with("border-bottom-width: 1px; border-color: oklch("));
        assert_eq!(css("rounded-xl"), "border-radius: 0.75rem");
        assert_eq!(css("rounded-full"), "border-radius: calc(infinity * 1px)");
        assert_eq!(css("rounded-t-lg"), "border-top-left-radius: 0.5rem; border-top-right-radius: 0.5rem");
        assert!(css("shadow-lg").starts_with("box-shadow: 0 10px 15px"));
    }

    #[test]
    fn variants_and_unknowns_are_reported() {
        let c = compile(&["hover:bg-red-500", "md:flex", "p-4", "wiggle", "[mask-type:alpha]"]);
        assert_eq!(c.variants, vec!["hover:bg-red-500", "md:flex"]);
        assert_eq!(c.unknown, vec!["wiggle"]);
        assert_eq!(c.decls, vec![("padding".into(), "1rem".into()), ("mask-type".into(), "alpha".into())]);
    }
}
