// SPDX-License-Identifier: AGPL-3.0-only
//! The project's design system (BUILD §11 System, step 10; D-156): tokens with light and dark
//! values, typography tokens, the screens frames are made for, and themes copied between
//! projects. Stored as JSON entries in the project doc (`tokens`, `screens`), so it syncs in
//! multiplayer like the task board.

use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

/// What a token holds; decides how its value is checked and how the inspector offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "lowercase")]
pub enum TokenKind {
    #[default]
    Color,
    /// A length: spacing, radius, sizes.
    Dimension,
    Number,
    /// A font family stack.
    Font,
    Shadow,
    /// A text style: family, size, weight, line height and tracking together.
    Typography,
    /// A material preset (glass etc., step 11).
    Material,
    Other,
}

/// A typography token's parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct TypeStyle {
    pub family: String,
    /// CSS length, e.g. `15px`.
    pub size: String,
    pub weight: String,
    /// Unitless ratio or a length, e.g. `1.5` or `24px`.
    pub line_height: String,
    /// e.g. `-0.01em`; empty for normal.
    #[serde(default)]
    pub tracking: String,
}

/// One design token. `name` is the CSS custom property without `--`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct Token {
    pub name: String,
    pub kind: TokenKind,
    /// The value in light mode (and in every mode when `dark` is empty).
    #[serde(default)]
    pub light: String,
    #[serde(default)]
    pub dark: Option<String>,
    /// Values in the project's own modes, by mode id (D-246): `{"high-contrast": "#000"}`. A mode
    /// without a value uses the light one.
    #[serde(default)]
    pub modes: BTreeMap<String, String>,
    /// Typography tokens keep their parts here; `light` holds the `font` shorthand.
    #[serde(default)]
    pub typography: Option<TypeStyle>,
    /// A folder in the token list: `brand`, `taste-linear`, …
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    #[specta(type = f64)]
    pub updated: i64,
    #[serde(default)]
    pub by: Option<String>,
}

/// A mode beside light and dark (D-246): "Brand B", "High contrast", "Compact". A frame names one
/// in its `theme` link, and its tokens take that mode's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    /// What frames and tokens hold: `high-contrast`. It stays when the mode is renamed.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub order: f64,
}

/// A mode's id from its name: lowercase letters, digits and dashes. Light and dark are built in.
pub fn mode_id(name: &str) -> Result<String, String> {
    let mut id = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    let id: String = id.trim_end_matches('-').chars().take(40).collect::<String>().trim_end_matches('-').to_owned();
    match id.as_str() {
        "" => Err(format!("{name:?} is not a mode name: use letters or digits")),
        "light" | "dark" => Err(format!("{id} is built in")),
        _ => Ok(id),
    }
}

/// `text` with the custom property `--old` (and its `-tracking` companion) named `--new`, when it
/// uses it. Longer names that merely start the same are left alone.
pub fn rename_var(text: &str, old: &str, new: &str) -> Option<String> {
    let name = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let find = format!("--{old}");
    let mut out = String::new();
    let mut rest = text;
    let mut hit = false;
    while let Some(i) = rest.find(&find) {
        let after = &rest[i + find.len()..];
        let tail = after.strip_prefix("-tracking").unwrap_or(after);
        let whole = !rest[..i].ends_with(name) && !tail.starts_with(name);
        out.push_str(&rest[..i]);
        out.push_str(if whole { "--" } else { &find });
        if whole {
            out.push_str(new);
            hit = true;
        }
        rest = after;
    }
    out.push_str(rest);
    hit.then_some(out)
}

/// A target width the design system declares (Design Studio, D-145). Frames record theirs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub width: f64,
    /// A starting height for new frames.
    pub height: f64,
    /// Sort position in the list.
    #[serde(default)]
    pub order: f64,
}

/// Phone 390, Tablet 834, Desktop 1440 (D-145).
pub fn default_screens() -> Vec<Screen> {
    vec![
        Screen { id: "phone".into(), name: "Phone".into(), width: 390.0, height: 844.0, order: 0.0 },
        Screen { id: "tablet".into(), name: "Tablet".into(), width: 834.0, height: 1194.0, order: 1.0 },
        Screen { id: "desktop".into(), name: "Desktop".into(), width: 1440.0, height: 900.0, order: 2.0 },
    ]
}

/// A project's theme as copied between projects: its tokens and screens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    /// Always `beryl-theme`, so a pasted clipboard is recognised.
    pub kind: String,
    pub version: u32,
    pub tokens: Vec<Token>,
    #[serde(default)]
    pub screens: Vec<Screen>,
    #[serde(default)]
    pub modes: Vec<Mode>,
}

pub const THEME_KIND: &str = "beryl-theme";

impl Theme {
    pub fn new(tokens: Vec<Token>, screens: Vec<Screen>) -> Theme {
        Theme { kind: THEME_KIND.into(), version: 1, tokens, screens, modes: Vec::new() }
    }

    /// Parses a theme from text (the clipboard). Refuses anything that is not a Beryl theme.
    pub fn parse(text: &str) -> Result<Theme, String> {
        let t: Theme = serde_json::from_str(text.trim()).map_err(|_| "That is not a Beryl theme.".to_owned())?;
        if t.kind != THEME_KIND {
            return Err("That is not a Beryl theme.".into());
        }
        Ok(t)
    }
}

/// `--` stripped; lowercase letters, digits and dashes, starting with a letter, at most 64.
pub fn token_name(raw: &str) -> Result<String, String> {
    let n = raw.trim().trim_start_matches("--").to_owned();
    let ok = !n.is_empty()
        && n.len() <= 64
        && n.starts_with(|c: char| c.is_ascii_lowercase())
        && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok { Ok(n) } else { Err(format!("{raw:?} is not a token name: use lowercase letters, digits and dashes")) }
}

/// Checks one value as the CSS property a token of `kind` stands in for.
fn check_value(kind: TokenKind, v: &str) -> Result<String, String> {
    let v = v.trim();
    if v.is_empty() {
        return Err("a token needs a value".into());
    }
    if v.contains(['{', '}', ';', '<', '>']) {
        return Err(format!("{v:?} is not a token value"));
    }
    let prop = match kind {
        TokenKind::Color => "color",
        TokenKind::Dimension => "margin-top",
        TokenKind::Font => "font-family",
        TokenKind::Shadow => "box-shadow",
        TokenKind::Typography => "font",
        TokenKind::Number => {
            return v.parse::<f64>().map(|_| v.to_owned()).map_err(|_| format!("{v:?} is not a number"));
        }
        // A material preset (D-165): `kind:glass;blur:6;…`, each setting checked.
        TokenKind::Material => {
            let parts = crate::material::parse_preset(v);
            if parts.is_empty() {
                return Err(format!("{v:?} is not a material (kind:glass;blur:6;…)"));
            }
            let checked: Result<Vec<String>, String> = parts.iter().filter(|(k, _)| k != "preset").map(|(k, x)| crate::material::check(k, x).map(|x| format!("{k}:{x}"))).collect();
            return checked.map(|c| c.join(";"));
        }
        TokenKind::Other => return Ok(v.to_owned()),
    };
    if v.contains("var(--") {
        // An alias of another token: checked when it resolves.
        return Ok(v.to_owned());
    }
    crate::css::validate(prop, v).map(|(_, v)| v).map_err(|r| format!("{v:?} is not a valid {kind:?} value ({r:?})").to_lowercase())
}

/// The `font` shorthand for a typography token.
pub fn font_shorthand(t: &TypeStyle) -> String {
    let fam = t.family.trim();
    let fam = if fam.contains(',') || fam.starts_with('"') || fam.starts_with('\'') {
        fam.to_owned()
    } else if fam.contains(' ') {
        format!("\"{fam}\", sans-serif")
    } else {
        format!("{fam}, sans-serif")
    };
    format!("{} {}/{} {}", t.weight.trim(), t.size.trim(), t.line_height.trim(), fam)
}

/// Normalises and checks a token before it is stored.
pub fn validate(mut t: Token) -> Result<Token, String> {
    t.name = token_name(&t.name)?;
    if t.kind == TokenKind::Typography {
        let ty = t.typography.clone().ok_or("a typography token needs its family, size, weight and line height")?;
        if ty.family.trim().is_empty() || ty.size.trim().is_empty() || ty.weight.trim().is_empty() {
            return Err("a typography token needs its family, size and weight".into());
        }
        let ty = TypeStyle { line_height: if ty.line_height.trim().is_empty() { "normal".into() } else { ty.line_height }, ..ty };
        crate::css::validate("font-size", &ty.size).map_err(|_| format!("{:?} is not a font size", ty.size))?;
        crate::css::validate("font-weight", &ty.weight).map_err(|_| format!("{:?} is not a font weight", ty.weight))?;
        crate::css::validate("line-height", &ty.line_height).map_err(|_| format!("{:?} is not a line height", ty.line_height))?;
        if !ty.tracking.trim().is_empty() {
            crate::css::validate("letter-spacing", &ty.tracking).map_err(|_| format!("{:?} is not a letter spacing", ty.tracking))?;
        }
        t.light = font_shorthand(&ty);
        t.dark = None;
        t.modes.clear();
        t.typography = Some(ty);
        return Ok(t);
    }
    t.typography = None;
    t.light = check_value(t.kind, &t.light)?;
    t.dark = match t.dark.as_deref().map(str::trim) {
        Some(d) if !d.is_empty() => Some(check_value(t.kind, d)?),
        _ => None,
    };
    let mut modes = BTreeMap::new();
    for (m, v) in std::mem::take(&mut t.modes) {
        if !v.trim().is_empty() {
            modes.insert(mode_id(&m)?, check_value(t.kind, &v)?);
        }
    }
    t.modes = modes;
    t.group = t.group.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty());
    t.description = t.description.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty());
    Ok(t)
}

/// The CSS every frame gets (D-156): light values on `:root`, dark values on any element marked
/// `data-b-theme="dark"` (a frame in dark mode), each other mode's the same way, and `-tracking` companions for type tokens.
pub fn tokens_css(tokens: &[Token]) -> String {
    let mut light = String::new();
    let mut dark = String::new();
    let mut modes: BTreeMap<&str, String> = BTreeMap::new();
    let mut sorted: Vec<&Token> = tokens.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    for t in sorted {
        light.push_str(&format!("--{}:{};", t.name, t.light));
        if let Some(ty) = &t.typography {
            let tr = if ty.tracking.trim().is_empty() { "normal" } else { ty.tracking.trim() };
            light.push_str(&format!("--{}-tracking:{tr};", t.name));
        }
        if let Some(d) = &t.dark {
            dark.push_str(&format!("--{}:{d};", t.name));
        }
        for (m, v) in &t.modes {
            modes.entry(m).or_default().push_str(&format!("--{}:{v};", t.name));
        }
    }
    let mut css = String::new();
    if !light.is_empty() {
        css.push_str(&format!(":root{{{light}}}"));
    }
    if !dark.is_empty() {
        css.push_str(&format!("[data-b-theme=\"dark\"]{{{dark}}}"));
    }
    for (m, v) in modes {
        css.push_str(&format!("[data-b-theme=\"{m}\"]{{{v}}}"));
    }
    css
}

/// How a pasted theme lands: `merge` adds and updates, keeping tokens the theme lacks;
/// `replace` makes the project's tokens exactly the theme's.
pub fn merge_tokens(current: &[Token], incoming: &[Token], replace: bool) -> (Vec<Token>, Vec<String>) {
    let mut out: Vec<Token> = if replace { Vec::new() } else { current.to_vec() };
    let mut removed = Vec::new();
    if replace {
        for c in current {
            if !incoming.iter().any(|i| i.name == c.name) {
                removed.push(c.name.clone());
            }
        }
    }
    for t in incoming {
        if let Some(slot) = out.iter_mut().find(|o| o.name == t.name) {
            *slot = t.clone();
        } else {
            out.push(t.clone());
        }
    }
    (out, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(name: &str, light: &str, dark: Option<&str>) -> Token {
        Token { name: name.into(), kind: TokenKind::Color, light: light.into(), dark: dark.map(Into::into), ..Token::default() }
    }

    #[test]
    fn names_and_values_are_checked() {
        assert_eq!(token_name("--brand-500").unwrap(), "brand-500");
        assert!(token_name("Brand").is_err());
        assert!(token_name("1x").is_err());
        assert!(validate(color("ink", "#111", Some("oklch(0.9 0.01 250)"))).is_ok());
        assert!(validate(color("ink", "not a colour", None)).is_err());
        assert!(validate(color("ink", "red; background: url(x)", None)).is_err());
        let t = Token { name: "space-4".into(), kind: TokenKind::Dimension, light: "16px".into(), ..Token::default() };
        assert_eq!(validate(t).unwrap().light, "16px");
        let t = Token { name: "alias".into(), kind: TokenKind::Color, light: "var(--ink)".into(), ..Token::default() };
        assert!(validate(t).is_ok());
    }

    #[test]
    fn modes_have_ids_values_and_css() {
        assert_eq!(mode_id(" High contrast! ").unwrap(), "high-contrast");
        assert!(mode_id("Dark").is_err());
        assert!(mode_id("…").is_err());
        let mut t = color("ink", "#111", Some("#eee"));
        t.modes = [("High contrast".to_owned(), "#000".to_owned()), ("brand-b".to_owned(), " ".to_owned())].into();
        let t = validate(t).unwrap();
        assert_eq!(t.modes.len(), 1, "an empty value is no value");
        assert!(tokens_css(std::slice::from_ref(&t)).ends_with("[data-b-theme=\"high-contrast\"]{--ink:#000;}"));
        let mut bad = t;
        bad.modes.insert("brand-b".into(), "red;}".into());
        assert!(validate(bad).is_err());
    }

    #[test]
    fn renaming_a_variable_leaves_longer_names_alone() {
        assert_eq!(rename_var("1px solid var(--ink)", "ink", "text").as_deref(), Some("1px solid var(--text)"));
        assert_eq!(rename_var("var(--ink-strong) var(--my--ink)", "ink", "text"), None);
        assert_eq!(rename_var("var(--body-tracking) var(--body) var(--body-2)", "body", "copy").as_deref(), Some("var(--copy-tracking) var(--copy) var(--body-2)"));
    }

    #[test]
    fn typography_tokens_become_a_font_shorthand_and_tracking() {
        let t = Token {
            name: "type-body".into(),
            kind: TokenKind::Typography,
            typography: Some(TypeStyle {
                family: "Inter Tight".into(),
                size: "15px".into(),
                weight: "450".into(),
                line_height: "1.5".into(),
                tracking: "-0.01em".into(),
            }),
            ..Token::default()
        };
        let t = validate(t).unwrap();
        assert_eq!(t.light, "450 15px/1.5 \"Inter Tight\", sans-serif");
        let css = tokens_css(&[t]);
        assert!(css.contains("--type-body:450 15px/1.5 \"Inter Tight\", sans-serif;"), "{css}");
        assert!(css.contains("--type-body-tracking:-0.01em;"), "{css}");
    }

    #[test]
    fn dark_values_apply_under_a_dark_frame() {
        let css = tokens_css(&[color("ground", "#fff", Some("#0b0b0c")), color("accent", "#3b5bfd", None)]);
        assert_eq!(css, ":root{--accent:#3b5bfd;--ground:#fff;}[data-b-theme=\"dark\"]{--ground:#0b0b0c;}");
    }

    #[test]
    fn themes_round_trip_and_merge_or_replace() {
        let theme = Theme::new(vec![color("ink", "#111", None)], default_screens());
        let text = serde_json::to_string(&theme).unwrap();
        assert_eq!(Theme::parse(&text).unwrap(), theme);
        assert!(Theme::parse("{\"kind\":\"other\",\"version\":1,\"tokens\":[]}").is_err());
        assert!(Theme::parse("hello").is_err());
        let cur = vec![color("ink", "#000", None), color("line", "#ddd", None)];
        let (merged, removed) = merge_tokens(&cur, &theme.tokens, false);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].light, "#111");
        assert!(removed.is_empty());
        let (replaced, removed) = merge_tokens(&cur, &theme.tokens, true);
        assert_eq!(replaced.len(), 1);
        assert_eq!(removed, vec!["line".to_owned()]);
    }
}
