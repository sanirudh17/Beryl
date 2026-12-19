// SPDX-License-Identifier: AGPL-3.0-only
//! CSS declarations: split a style string, validate each declaration with lightningcss, and
//! normalize it so unchanged values serialize to the same bytes (D-004). Values are kept as the
//! author wrote them (whitespace collapsed, numbers trimmed); lightningcss only judges them.

use lightningcss::properties::{Property, PropertyId};
use lightningcss::stylesheet::ParserOptions;
use std::cell::RefCell;
use std::collections::HashMap;

/// Why a declaration was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    UnknownProperty,
    InvalidValue,
    ExternalUrl,
}

impl Refusal {
    pub fn describe(&self, name: &str, value: &str) -> String {
        match self {
            Refusal::UnknownProperty => format!("{name} (not a CSS property)"),
            Refusal::InvalidValue => format!("{name}: {value} (not a valid value)"),
            Refusal::ExternalUrl => format!(
                "{name}: {value} (only data: images and beryl-asset: files load; import files as assets)"
            ),
        }
    }
}

thread_local! {
    static CACHE: RefCell<HashMap<(String, String), Result<String, Refusal>>> = RefCell::new(HashMap::new());
}

/// Splits `a: b; c: d` into declarations, respecting quotes and parentheses.
pub fn split_declarations(style: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut start = 0;
    let bytes: Vec<(usize, char)> = style.char_indices().collect();
    let mut push = |s: &str| {
        if let Some((n, v)) = s.split_once(':') {
            let n = n.trim();
            let v = v.trim();
            if !n.is_empty() && !v.is_empty() {
                out.push((n.to_owned(), v.to_owned()));
            }
        }
    };
    for &(i, c) in &bytes {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, ';') if depth <= 0 => {
                push(&style[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    push(&style[start..]);
    out
}

/// Collapses whitespace and trims redundant zeros in decimal numbers (`1.50px` → `1.5px`,
/// `0.50` → `.5` is *not* done: a leading zero stays).
pub fn normalize_value(v: &str) -> String {
    let collapsed = v.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::with_capacity(collapsed.len());
    let chars: Vec<char> = collapsed.chars().collect();
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            out.push(c);
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            out.push(c);
            i += 1;
            continue;
        }
        let starts_number = c.is_ascii_digit() && (i == 0 || !is_ident_char(chars[i - 1]));
        if starts_number {
            let s = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let num: String = chars[s..i].iter().collect();
                let trimmed = num.trim_end_matches('0').trim_end_matches('.');
                out.push_str(trimmed);
            } else {
                out.extend(&chars[s..i]);
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '#'
}

/// Every `url(…)` in a value points at something that loads offline.
fn urls_ok(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(i) = rest.find("url(") {
        let inner = rest[i + 4..].trim_start().trim_start_matches(['"', '\'']);
        let ok = inner.starts_with('#')
            || inner.starts_with("beryl-asset:")
            || inner.starts_with("data:image/");
        if !ok {
            return false;
        }
        rest = &rest[i + 4..];
    }
    !lower.contains("expression(") && !lower.contains("javascript:")
}

/// Validates one declaration and returns its normalized `(name, value)`.
pub fn validate(name: &str, value: &str) -> Result<(String, String), Refusal> {
    let name = name.trim().to_ascii_lowercase();
    let value = value.trim().trim_end_matches("!important").trim();
    let key = (name.clone(), value.to_owned());
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit.map(|v| (name, v));
    }
    let result = check(&name, value);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 8192 {
            c.clear();
        }
        c.insert(key, result.clone());
    });
    result.map(|v| (name, v))
}

fn check(name: &str, value: &str) -> Result<String, Refusal> {
    if value.is_empty() {
        return Err(Refusal::InvalidValue);
    }
    if !urls_ok(value) {
        return Err(Refusal::ExternalUrl);
    }
    let normalized = normalize_value(value);
    if let Some(custom) = name.strip_prefix("--") {
        return if !custom.is_empty() && custom.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            Ok(normalized)
        } else {
            Err(Refusal::UnknownProperty)
        };
    }
    let id = PropertyId::from(name);
    if matches!(id, PropertyId::Custom(_)) {
        // Real properties the parser does not know yet: accepted with plain-token values.
        return if UNPARSED_KNOWN.contains(&name) && plain_tokens(value) { Ok(normalized) } else { Err(Refusal::UnknownProperty) };
    }
    // CSS-wide keywords are valid on every standard property, and `none` is standard on visual,
    // shadow, border, outline, filter, transform, layout and media properties where lightningcss
    // can return `Property::Unparsed` or fail on shorthand resets.
    let lower = normalized.to_ascii_lowercase();
    if matches!(lower.as_str(), "initial" | "inherit" | "unset" | "revert" | "revert-layer") {
        return Ok(normalized);
    }
    if lower == "none" && NONE_ALLOWED.contains(&name) {
        return Ok(normalized);
    }
    let uses_var = value.contains("var(") || value.contains("env(");
    match Property::parse_string(id, value, ParserOptions::default()) {
        Ok(Property::Unparsed(_)) if uses_var => Ok(normalized),
        Ok(Property::Unparsed(_) | Property::Custom(_)) => Err(Refusal::InvalidValue),
        Ok(_) => Ok(normalized),
        Err(_) => Err(Refusal::InvalidValue),
    }
}

/// Standard CSS properties that explicitly accept the keyword `none`.
const NONE_ALLOWED: &[&str] = &[
    "box-shadow",
    "text-shadow",
    "filter",
    "backdrop-filter",
    "-webkit-backdrop-filter",
    "transform",
    "background",
    "background-image",
    "border",
    "border-top",
    "border-right",
    "border-bottom",
    "border-left",
    "border-style",
    "border-top-style",
    "border-right-style",
    "border-bottom-style",
    "border-left-style",
    "outline",
    "outline-style",
    "animation",
    "animation-name",
    "transition",
    "transition-property",
    "text-decoration",
    "text-decoration-line",
    "text-transform",
    "list-style",
    "list-style-type",
    "appearance",
    "-webkit-appearance",
    "clip-path",
    "mask",
    "mask-image",
    "-webkit-mask-image",
    "max-width",
    "max-height",
    "pointer-events",
    "user-select",
    "-webkit-user-select",
    "resize",
    "content",
    "clear",
    "float",
    "display",
    "contain",
    "mix-blend-mode",
    "touch-action",
    "scroll-snap-type",
    "grid-template-columns",
    "grid-template-rows",
    "grid-template-areas",
    "flex",
    "line-clamp",
    "-webkit-line-clamp",
    "scrollbar-width",
];

/// Standard (or widely shipped) properties lightningcss does not model, so `PropertyId` calls them
/// custom. Designs use them for type and media details agents are told to get right.
const UNPARSED_KNOWN: &[&str] = &[
    "font-variant-numeric",
    "font-variant-ligatures",
    "font-feature-settings",
    "font-variation-settings",
    "font-optical-sizing",
    "font-synthesis",
    "text-wrap",
    "text-wrap-mode",
    "text-wrap-style",
    "text-box",
    "text-box-trim",
    "text-box-edge",
    "text-underline-offset",
    "white-space-collapse",
    "isolation",
    "object-fit",
    "object-position",
    "scrollbar-width",
    "line-clamp",
    "-webkit-line-clamp",
    "-webkit-box-orient",
    "-webkit-font-smoothing",
    "field-sizing",
    "interpolate-size",
];

/// Identifiers, numbers, quoted feature tags, commas, slashes and simple functions; nothing that
/// could close the declaration or reach outside.
fn plain_tokens(v: &str) -> bool {
    v.len() <= 200
        && v.chars().all(|c| c.is_ascii_alphanumeric() || " -_.,%/()\"'#+".contains(c))
        && !v.to_ascii_lowercase().contains("url(")
        && !v.to_ascii_lowercase().contains("expression")
}

/// Parses a style attribute: the valid declarations in order (a repeated property keeps its
/// last value at its first position) and a line per refused one.
pub fn parse_style(style: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut kept: Vec<(String, String)> = Vec::new();
    let mut refused = Vec::new();
    for (n, v) in split_declarations(style) {
        match validate(&n, &v) {
            Ok((n, v)) => set_decl(&mut kept, n, v),
            Err(r) => refused.push(r.describe(&n, &v)),
        }
    }
    (kept, refused)
}

/// Sets a declaration in an ordered list, keeping its position when it already exists.
pub fn set_decl(list: &mut Vec<(String, String)>, name: String, value: String) {
    if let Some(slot) = list.iter_mut().find(|(n, _)| *n == name) {
        slot.1 = value;
    } else {
        list.push((name, value));
    }
}

/// `a: b; c: d` in list order.
pub fn to_style_attr(decls: &[(String, String)]) -> String {
    decls.iter().map(|(n, v)| format!("{n}: {v}")).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_normalizes() {
        assert_eq!(validate("Padding", " 4px   8px ").unwrap(), ("padding".into(), "4px 8px".into()));
        assert_eq!(validate("margin-top", "1.50px").unwrap().1, "1.5px");
        assert_eq!(validate("opacity", "0.50").unwrap().1, "0.5");
        assert_eq!(validate("color", "var(--ink)").unwrap().1, "var(--ink)");
        assert_eq!(validate("--brand", "#ff0").unwrap().1, "#ff0");
        assert_eq!(validate("color", "banana"), Err(Refusal::InvalidValue));
        assert_eq!(validate("colour", "red"), Err(Refusal::UnknownProperty));
        assert_eq!(validate("background", "url(https://x.test/a.png)"), Err(Refusal::ExternalUrl));
        assert!(validate("background", "url(data:image/png;base64,AAAA)").is_ok());
        assert_eq!(validate("width", "calc(100% - 4px)").unwrap().1, "calc(100% - 4px)");
        assert_eq!(validate("color", "red !important").unwrap().1, "red");
        assert_eq!(validate("box-shadow", "none").unwrap().1, "none");
        assert_eq!(validate("object-position", "45% 40%").unwrap().1, "45% 40%");
        assert_eq!(validate("text-shadow", "none").unwrap().1, "none");
        assert_eq!(validate("backdrop-filter", "none").unwrap().1, "none");
        assert_eq!(validate("filter", "none").unwrap().1, "none");
        assert_eq!(validate("border", "none").unwrap().1, "none");
        assert_eq!(validate("outline", "none").unwrap().1, "none");
        assert_eq!(validate("transform", "none").unwrap().1, "none");
        assert_eq!(validate("color", "inherit").unwrap().1, "inherit");
        assert_eq!(validate("padding", "unset").unwrap().1, "unset");
    }

    #[test]
    fn splits_with_parens_and_quotes() {
        let d = split_declarations("background: url(\"data:image/png;base64,a;b\"); font-family: 'A;B', serif;");
        assert_eq!(d.len(), 2);
        assert_eq!(d[1].1, "'A;B', serif");
        let (kept, refused) = parse_style("color: red; colour: blue; color: green; padding: 2px");
        assert_eq!(kept, vec![("color".into(), "green".into()), ("padding".into(), "2px".into())]);
        assert_eq!(refused.len(), 1);
    }

    #[test]
    fn numbers_inside_names_are_left_alone() {
        assert_eq!(normalize_value("h1.50 1.50em"), "h1.50 1.5em");
        assert_eq!(normalize_value("\"1.50\""), "\"1.50\"");
    }
}

#[cfg(test)]
mod unparsed_known {
    use super::validate;

    #[test]
    fn accepts_real_properties_the_parser_lacks() {
        assert!(validate("font-variant-numeric", "tabular-nums").is_ok());
        assert!(validate("text-wrap", "balance").is_ok());
        assert!(validate("object-fit", "cover").is_ok());
        assert!(validate("font-feature-settings", "\"ss01\" 1, \"tnum\"").is_ok());
        assert!(validate("-webkit-line-clamp", "3").is_ok());
    }

    #[test]
    fn still_refuses_made_up_properties_and_unsafe_values() {
        assert!(validate("font-variantt-numeric", "tabular-nums").is_err());
        assert!(validate("object-fit", "cover; background: red").is_err());
        assert!(validate("object-fit", "url(x)").is_err());
        assert!(validate("text-wrap", "}<script>").is_err());
    }
}
