// SPDX-License-Identifier: AGPL-3.0-only
//! Motion (step 11, D-160): named keyframes a layer's `animation` can play. Built-in motions
//! always exist; a project adds its own (the `motions` map), and `@keyframes` in HTML an agent
//! writes are kept as project motions instead of being dropped. All of them reach frames, the
//! render window and exports as one stylesheet with the design tokens.

use serde::{Deserialize, Serialize};
use specta::Type;

/// One named animation: the body of an `@keyframes` rule, every declaration validated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Motion {
    pub name: String,
    /// `from{…} 50%{…} to{…}`: the inside of `@keyframes name { … }`, normalized.
    pub keyframes: String,
    /// What it is for, in a few words (built-ins carry one).
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub builtin: bool,
}

/// Built-in motions: entrances, loops and attention, enough for a prototype and a taste board.
pub const BUILTIN: &[(&str, &str, &str)] = &[
    ("fade-in", "from{opacity:0}to{opacity:1}", "Entrance: fades in"),
    ("rise", "from{opacity:0;transform:translateY(12px)}to{opacity:1;transform:none}", "Entrance: fades in rising 12px"),
    ("scale-in", "from{opacity:0;transform:scale(.94)}to{opacity:1;transform:none}", "Entrance: grows in from 94%"),
    ("slide-in", "from{opacity:0;transform:translateX(-16px)}to{opacity:1;transform:none}", "Entrance: slides in from the left"),
    ("pulse", "0%,100%{transform:scale(1)}50%{transform:scale(1.06)}", "Loop: breathes 6% larger"),
    ("float", "0%,100%{transform:translateY(0)}50%{transform:translateY(-6px)}", "Loop: floats 6px up and down"),
    ("spin", "to{transform:rotate(360deg)}", "Loop: one full turn (loaders)"),
    ("blink", "0%,100%{opacity:1}50%{opacity:.35}", "Loop: dims to 35% (typing, live)"),
    ("shimmer", "from{background-position:-200% 0}to{background-position:200% 0}", "Loop: moves a wide gradient across (skeletons)"),
    ("wiggle", "0%,100%{transform:rotate(0)}25%{transform:rotate(-4deg)}75%{transform:rotate(4deg)}", "Attention: a small shake"),
    ("bar", "0%{transform:scaleX(.08)}60%{transform:scaleX(1)}100%{transform:scaleX(1);opacity:0}", "Loop: fills a bar from the left (progress)"),
];

/// For still documents (screenshots, measuring): every animation shown at its end, every
/// transition skipped, so a capture never catches a layer mid-entrance.
pub const SETTLED_CSS: &str = "*,*::before,*::after{animation-delay:-60s!important;animation-play-state:paused!important;transition:none!important}";

/// Dials (D-163): live controls bound to a frame's values, tuned on a floating panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Dial {
    pub label: String,
    /// slider, color, toggle or select.
    pub kind: String,
    /// The layer the value lives on (the frame itself for its CSS variables).
    pub node: String,
    /// A CSS property or a custom property (`--accent`).
    pub prop: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    /// Unit for sliders (`px`, `%`, `ms`, or empty).
    #[serde(default)]
    pub unit: String,
    /// Values for select; [off, on] for toggle.
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Dials {
    pub frame: String,
    pub dials: Vec<Dial>,
}

pub fn check_dials(d: &Dials) -> Result<(), String> {
    if d.dials.is_empty() || d.dials.len() > 24 {
        return Err("a dial panel holds 1 to 24 dials".into());
    }
    for x in &d.dials {
        if !matches!(x.kind.as_str(), "slider" | "color" | "toggle" | "select") {
            return Err(format!("{:?} is not a dial kind (slider, color, toggle, select)", x.kind));
        }
        let p = x.prop.trim();
        let ok = (p.starts_with("--") && p.len() > 2) || !matches!(crate::css::validate(p, "inherit"), Err(crate::css::Refusal::UnknownProperty));
        if !ok || p.is_empty() {
            return Err(format!("{p:?} is not a CSS property"));
        }
        if x.kind == "slider" && (x.min.is_none() || x.max.is_none()) {
            return Err(format!("slider {:?} needs min and max", x.label));
        }
        if (x.kind == "select" && x.options.len() < 2) || (x.kind == "toggle" && x.options.len() != 2) {
            return Err(format!("{} {:?} needs its options (toggle: [off, on])", x.kind, x.label));
        }
    }
    Ok(())
}

/// How a prototype moves between frames (D-162).
pub const TRANSITIONS: &[&str] = &["instant", "dissolve", "slide-left", "slide-right", "slide-up", "slide-down", "push-left", "push-right"];

/// `prop: value; prop: value` checked and normalized like any style (breakpoint overrides).
pub fn declarations(text: &str) -> Result<String, String> {
    let mut out = Vec::new();
    for d in text.split(';') {
        let d = d.trim();
        if d.is_empty() {
            continue;
        }
        let (k, v) = d.split_once(':').ok_or_else(|| format!("{d:?} is not a declaration"))?;
        let (k, v) = crate::css::validate(k, v).map_err(|e| e.describe(k.trim(), v.trim()))?;
        out.retain(|(o, _): &(String, String)| *o != k);
        out.push((k, v));
    }
    if text.len() > 4000 {
        return Err("too many declarations for one breakpoint".into());
    }
    Ok(out.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(";"))
}

/// Container queries for the breakpoint links (`bp-<width>`) of some nodes: the frame root is the
/// container, so a frame (or a mirror) narrower than the width takes the overrides.
pub fn responsive_css<'a>(nodes: impl Iterator<Item = (&'a str, &'a [(String, String)])>) -> String {
    let mut by_width: std::collections::BTreeMap<u32, String> = Default::default();
    for (id, link) in nodes {
        for (k, v) in link {
            if let Some(w) = k.strip_prefix("bp-").and_then(|w| w.parse::<u32>().ok()) {
                by_width.entry(w).or_default().push_str(&format!("[data-b-id=\"{id}\"]{{{}}}", v.replace(';', "!important;") + "!important"));
            }
        }
    }
    // Wider breakpoints first, so a narrower one wins where both apply.
    by_width.iter().rev().map(|(w, rules)| format!("@container (max-width: {w}px){{{rules}}}")).collect()
}

pub fn builtins() -> Vec<Motion> {
    BUILTIN
        .iter()
        .map(|(n, k, note)| Motion { name: (*n).into(), keyframes: (*k).into(), note: (*note).into(), builtin: true })
        .collect()
}

/// A motion name: lowercase letters, digits and dashes, starting with a letter.
pub fn valid_name(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty()
        && b.len() <= 48
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Parses and validates keyframes (the body, or a whole `@keyframes name {…}` rule) and returns
/// the normalized body. Every declaration must pass Beryl's CSS checks.
pub fn normalize(name: &str, keyframes: &str) -> Result<String, String> {
    if !valid_name(name) {
        return Err(format!("{name:?} is not a motion name (lowercase letters, digits and dashes)"));
    }
    let body = keyframes.trim();
    let body = match body.strip_prefix("@keyframes") {
        Some(rest) => {
            let open = rest.find('{').ok_or("a @keyframes rule needs a body")?;
            let close = rest.rfind('}').ok_or("a @keyframes rule needs a body")?;
            rest[open + 1..close].trim().to_owned()
        }
        None => body.to_owned(),
    };
    let mut out = String::new();
    let mut rest = body.as_str();
    let mut steps = 0;
    while !rest.trim().is_empty() {
        let open = rest.find('{').ok_or("each step is `offset { declarations }`")?;
        let close = rest[open..].find('}').ok_or("a step is not closed")? + open;
        let sel = rest[..open].trim();
        for part in sel.split(',') {
            let p = part.trim();
            let ok = p == "from"
                || p == "to"
                || p.strip_suffix('%').and_then(|n| n.trim().parse::<f64>().ok()).is_some_and(|n| (0.0..=100.0).contains(&n));
            if !ok {
                return Err(format!("{p:?} is not a keyframe offset (from, to or a percentage)"));
            }
        }
        let mut decls = Vec::new();
        for d in rest[open + 1..close].split(';') {
            let d = d.trim();
            if d.is_empty() {
                continue;
            }
            let (k, v) = d.split_once(':').ok_or_else(|| format!("{d:?} is not a declaration"))?;
            let (k, v) = crate::css::validate(k, v).map_err(|e| e.describe(k.trim(), v.trim()))?;
            decls.push(format!("{k}:{v}"));
        }
        let sel: Vec<&str> = sel.split(',').map(str::trim).collect();
        out.push_str(&format!("{}{{{}}}", sel.join(","), decls.join(";")));
        steps += 1;
        rest = &rest[close + 1..];
    }
    if steps == 0 {
        return Err("keyframes need at least one step".into());
    }
    Ok(out)
}

/// `@keyframes` rules for every motion; project motions win over built-ins with the same name.
pub fn css(project: &[Motion]) -> String {
    let mut all = builtins();
    for m in project {
        all.retain(|b| b.name != m.name);
        all.push(m.clone());
    }
    all.iter().map(|m| format!("@keyframes {}{{{}}}", m.name, m.keyframes)).collect()
}

/// `@keyframes` rules inside `<style>` blocks of some HTML, as motions (invalid ones skipped).
pub fn in_html(html: &str) -> Vec<Motion> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<style") {
        let start = at + i;
        let Some(open_end) = lower[start..].find('>') else { break };
        let body_start = start + open_end + 1;
        let Some(end) = lower[body_start..].find("</style") else { break };
        let css = &html[body_start..body_start + end];
        out.extend(keyframes_in_css(css));
        at = body_start + end;
    }
    out
}

fn keyframes_in_css(css: &str) -> Vec<Motion> {
    let mut out = Vec::new();
    let mut rest = css;
    while let Some(i) = rest.find("@keyframes") {
        let after = &rest[i + 10..];
        let Some(open) = after.find('{') else { break };
        let name = after[..open].trim().trim_matches(['"', '\'']).to_owned();
        // Find the matching close brace.
        let mut depth = 0;
        let mut close = None;
        for (j, c) in after[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + j);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { break };
        if let Ok(k) = normalize(&name, &after[open + 1..close]) {
            out.push(Motion { name, keyframes: k, note: String::new(), builtin: false });
        }
        rest = &after[close + 1..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframes_are_validated_and_normalized() {
        assert_eq!(normalize("pop", "from { opacity: 0 } to { opacity: 1; transform: scale(1) }").unwrap(), "from{opacity:0}to{opacity:1;transform:scale(1)}");
        assert_eq!(normalize("pop", "@keyframes pop { 0%, 50% { opacity: .5 } }").unwrap(), "0%,50%{opacity:.5}");
        assert!(normalize("Pop", "from{opacity:0}").is_err());
        assert!(normalize("pop", "sideways{opacity:0}").is_err());
        assert!(normalize("pop", "from{background:url(https://x.y/a.png)}").is_err());
        for (n, k, _) in BUILTIN {
            assert_eq!(normalize(n, k).as_deref(), Ok(*k), "{n}");
        }
    }

    #[test]
    fn keyframes_in_html_become_motions_and_project_wins() {
        let html = "<style>.a{color:red} @keyframes glow { from { opacity: .4 } to { opacity: 1 } } @keyframes bad { x { } }</style><div class=a></div>";
        let found = in_html(html);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "glow");
        let css = css(&[Motion { name: "pulse".into(), keyframes: "to{opacity:0}".into(), note: String::new(), builtin: false }]);
        assert!(css.contains("@keyframes pulse{to{opacity:0}}"));
        assert_eq!(css.matches("@keyframes pulse").count(), 1);
        assert!(css.contains("@keyframes rise{"));
    }
}

#[cfg(test)]
mod dial_tests {
    use super::*;

    fn dial(kind: &str, prop: &str) -> Dial {
        Dial { label: "x".into(), kind: kind.into(), node: "n".into(), prop: prop.into(), min: Some(0.0), max: Some(10.0), step: None, unit: "px".into(), options: vec!["a".into(), "b".into()] }
    }

    #[test]
    fn dials_are_checked() {
        assert!(check_dials(&Dials { frame: "f".into(), dials: vec![dial("slider", "padding"), dial("color", "--accent"), dial("toggle", "display")] }).is_ok());
        assert!(check_dials(&Dials { frame: "f".into(), dials: vec![dial("knob", "padding")] }).is_err());
        assert!(check_dials(&Dials { frame: "f".into(), dials: vec![dial("slider", "paddingg")] }).is_err());
        assert!(check_dials(&Dials { frame: "f".into(), dials: vec![] }).is_err());
    }
}
