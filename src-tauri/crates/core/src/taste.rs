// SPDX-License-Identifier: AGPL-3.0-only
//! Taste boards (BUILD §8, step 10, D-159): a source's taste measured, written down as 4–12
//! role-named values and 3–6 numeric rules, and shown as a board of editable pieces.
//!
//! The method is ported from ibelick's `extract-taste` skill (MIT, see NOTICE): measure first
//! (a palette with shares for pictures, a digest of what actually renders for pages), then values
//! named by role, never by the source; rules with numbers, one line each; pieces that are
//! elements, not sections. Beryl never keeps the source's images or font files: fonts are swapped
//! for the closest open face and the swap is noted, and pictures are redrawn in CSS.
//!
//! Everything here is pure: measuring happens in the app (a hidden window for sites, the render
//! window for frames, the image decoder for pictures, the editor for video stills).

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::design::{Token, TokenKind};

// ---------- palette ----------

/// One colour of a palette and how much of the picture it covers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Swatch {
    pub hex: String,
    /// Percent of the measured pixels, one decimal.
    pub share: f64,
    /// Relative lightness 0–100.
    pub lum: u8,
    /// Saturation 0–100.
    pub sat: u8,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    pub colours: Vec<Swatch>,
    /// Percent of pixels that are light (luminance > 160 of 255) and dark (< 60).
    pub light: u8,
    pub dark: u8,
}

fn lum(p: [f64; 3]) -> f64 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

fn sat(p: [f64; 3]) -> f64 {
    let mx = p[0].max(p[1]).max(p[2]);
    let mn = p[0].min(p[1]).min(p[2]);
    if mx > 0.0 { (mx - mn) / mx } else { 0.0 }
}

pub fn hex(p: [f64; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", p[0].round().clamp(0.0, 255.0) as u8, p[1].round().clamp(0.0, 255.0) as u8, p[2].round().clamp(0.0, 255.0) as u8)
}

/// `#rrggbb` (or `#rgb`, or `#rrggbb @ 40%` from a digest) to its channels.
pub fn rgb(h: &str) -> Option<[f64; 3]> {
    let h = h.split_whitespace().next()?.trim_start_matches('#');
    let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.get(..6)?.to_owned() };
    let v = u32::from_str_radix(&h, 16).ok()?;
    Some([f64::from((v >> 16) & 255), f64::from((v >> 8) & 255), f64::from(v & 255)])
}

/// A palette of up to ten colours from RGBA pixels (any size: it samples at most 220 px a side).
/// K-means seeded by luminance quantiles, so the same picture always gives the same palette; near
/// duplicates (closer than 18 in sRGB) merge.
pub fn palette(rgba: &[u8], width: u32, height: u32) -> Palette {
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    let step = (w.max(h) as f64 / 220.0).ceil().max(1.0) as usize;
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let i = (y * w + x) * 4;
            if i + 3 < rgba.len() && rgba[i + 3] > 200 {
                pts.push([f64::from(rgba[i]), f64::from(rgba[i + 1]), f64::from(rgba[i + 2])]);
            }
        }
    }
    if pts.is_empty() {
        return Palette::default();
    }
    let mut sorted = pts.clone();
    sorted.sort_by(|a, b| lum(*a).total_cmp(&lum(*b)));
    const K: usize = 10;
    let mut cs: Vec<[f64; 3]> = (0..K).map(|i| sorted[((i as f64 + 0.5) / K as f64 * sorted.len() as f64) as usize]).collect();
    let mut lab = vec![0usize; pts.len()];
    for _ in 0..14 {
        let mut sum = vec![[0.0f64; 4]; K];
        for (i, p) in pts.iter().enumerate() {
            let mut best = 0;
            let mut bd = f64::INFINITY;
            for (k, c) in cs.iter().enumerate() {
                let d = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2);
                if d < bd {
                    bd = d;
                    best = k;
                }
            }
            lab[i] = best;
            let s = &mut sum[best];
            s[0] += p[0];
            s[1] += p[1];
            s[2] += p[2];
            s[3] += 1.0;
        }
        for (k, c) in cs.iter_mut().enumerate() {
            let s = sum[k];
            if s[3] > 0.0 {
                *c = [s[0] / s[3], s[1] / s[3], s[2] / s[3]];
            }
        }
    }
    let mut counts = [0usize; K];
    for k in &lab {
        counts[*k] += 1;
    }
    let mut order: Vec<usize> = (0..K).collect();
    order.sort_by(|a, b| counts[*b].cmp(&counts[*a]).then(a.cmp(b)));
    let mut merged: Vec<([f64; 3], usize)> = Vec::new();
    for k in order {
        if counts[k] == 0 {
            continue;
        }
        let c = cs[k];
        if let Some(m) = merged.iter_mut().find(|(o, _)| ((o[0] - c[0]).powi(2) + (o[1] - c[1]).powi(2) + (o[2] - c[2]).powi(2)).sqrt() < 18.0) {
            m.1 += counts[k];
        } else {
            merged.push((c, counts[k]));
        }
    }
    let total = pts.len() as f64;
    Palette {
        colours: merged
            .iter()
            .map(|(c, n)| Swatch {
                hex: hex(*c),
                share: (*n as f64 / total * 1000.0).round() / 10.0,
                lum: (lum(*c) / 2.55).round() as u8,
                sat: (sat(*c) * 100.0).round() as u8,
            })
            .collect(),
        light: (pts.iter().filter(|p| lum(**p) > 160.0).count() as f64 / total * 100.0).round() as u8,
        dark: (pts.iter().filter(|p| lum(**p) < 60.0).count() as f64 / total * 100.0).round() as u8,
    }
}

// ---------- digest (what a page renders) ----------

/// One counted value of a digest, weighted by characters or area.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Tally {
    pub value: String,
    pub weight: f64,
    pub sample: Option<String>,
}

/// One text style in use.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct TypeUse {
    pub family: String,
    pub size: f64,
    /// Line height as a ratio of the size; 0 for `normal`.
    pub line: f64,
    pub weight: u16,
    /// Letter spacing in em.
    pub tracking: f64,
    pub tag: String,
    pub upper: bool,
    /// Characters set in it.
    pub chars: f64,
    pub sample: String,
}

/// What a page (or a frame) actually renders, from the digest script.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Digest {
    pub title: String,
    pub url: String,
    pub background: Option<String>,
    pub color_scheme: String,
    pub fonts: Vec<String>,
    pub types: Vec<TypeUse>,
    pub ink: Vec<Tally>,
    pub fill: Vec<Tally>,
    pub lines: Vec<Tally>,
    pub radius: Vec<Tally>,
    pub shadow: Vec<Tally>,
    pub gradients: Vec<Tally>,
    pub spacing: Vec<Tally>,
    pub transitions: Vec<Tally>,
    pub animations: Vec<Tally>,
    /// Percent of the first screen drawn by canvas, video or iframes (the digest cannot see in).
    pub drawn: f64,
}

/// Motion and stills from a video (the editor samples it at 10 fps).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoStats {
    pub seconds: f64,
    /// Times of hard cuts, in seconds.
    pub cuts: Vec<f64>,
    /// Mean change between consecutive stills, 0–100: how much it moves.
    pub motion: f64,
    /// The top colours of each sampled still, in order.
    pub stills: Vec<Vec<String>>,
}

// ---------- the taste ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    #[default]
    Image,
    Url,
    Video,
    Frame,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct TasteSource {
    pub kind: SourceKind,
    /// The URL, the file name (never its path), or the frame's name.
    pub label: String,
}

/// A value named by its role (`ground`, `ink`, `ink-soft`, `line`, `accent`, `panel`, `sans`,
/// `display`, `mono`, `radius`, `ease`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct TasteValue {
    pub role: String,
    pub value: String,
}

/// A text style of the taste, for the type scale.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct TasteType {
    /// `display`, `heading`, `body`, `small`, `label`…
    pub role: String,
    pub family: String,
    pub size: f64,
    pub line: f64,
    pub weight: u16,
    pub tracking: f64,
    pub upper: bool,
}

/// A family the source uses, and the open face Beryl sets it in.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct FontUse {
    pub family: String,
    pub swap: Option<String>,
    pub weights: Vec<u16>,
}

impl FontUse {
    /// The face to set it in (an open family's "Variable" build is the family itself).
    pub fn face(&self) -> String {
        match &self.swap {
            Some(s) => s.clone(),
            None => {
                let f = self.family.trim();
                let lower = f.to_lowercase();
                let cut = [" variable", " var", " vf"].iter().find(|s| lower.ends_with(*s)).map(|s| f.len() - s.len()).unwrap_or(f.len());
                f[..cut].to_owned()
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Taste {
    pub id: String,
    pub name: String,
    pub source: TasteSource,
    /// One line: what it feels like.
    pub feels: String,
    /// 4–12 values by role.
    pub values: Vec<TasteValue>,
    /// 3–6 one-line rules, each with a number.
    pub rules: Vec<String>,
    /// Font swaps, one line each ("Söhne → Inter").
    pub swaps: Vec<String>,
    pub avoid: String,
    pub palette: Vec<Swatch>,
    pub type_scale: Vec<TasteType>,
    pub fonts: Vec<FontUse>,
    pub radii: Vec<String>,
    pub shadows: Vec<String>,
    /// Transitions and animations measured, as CSS (`160ms cubic-bezier(.2,0,0,1)`).
    pub motion: Vec<String>,
    /// What was not measured, said plainly (`type not measured: the source is a picture`).
    pub notes: Vec<String>,
    /// The page the board is on.
    pub board: Option<String>,
    /// The taste agents design in by default.
    pub active: bool,
    #[specta(type = f64)]
    pub updated: i64,
    pub by: Option<String>,
}

impl Taste {
    pub fn value(&self, role: &str) -> Option<&str> {
        self.values.iter().find(|v| v.role == role).map(|v| v.value.as_str())
    }

    fn v(&self, role: &str, or: &str) -> String {
        self.value(role).unwrap_or(or).to_owned()
    }

    /// A short, token-safe name: `linear`, `harbor-poster`.
    pub fn slug(&self) -> String {
        slug(&self.name)
    }
}

pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
        if s.len() >= 24 {
            break;
        }
    }
    let s = s.trim_end_matches('-').to_owned();
    if s.is_empty() || !s.starts_with(|c: char| c.is_ascii_lowercase()) { format!("t{s}") } else { s }
}

pub const ROLES: &[&str] = &["ground", "panel", "ink", "ink-soft", "line", "accent", "accent-ink", "sans", "display", "mono", "radius", "ease"];

/// Checks and tidies a taste: 4–12 values, 3–6 one-line rules with numbers.
pub fn validate(mut t: Taste) -> Result<Taste, String> {
    t.name = t.name.trim().to_owned();
    if t.name.is_empty() {
        return Err("a taste needs a name".into());
    }
    t.values.retain(|v| !v.role.trim().is_empty() && !v.value.trim().is_empty());
    for v in &mut t.values {
        v.role = v.role.trim().to_lowercase();
        v.value = v.value.trim().to_owned();
        if !v.role.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err(format!("{:?} is not a role: use lowercase letters and dashes", v.role));
        }
        if v.value.contains([';', '{', '}', '<']) {
            return Err(format!("the value of {} is not a plain CSS value", v.role));
        }
    }
    let mut seen = std::collections::HashSet::new();
    t.values.retain(|v| seen.insert(v.role.clone()));
    if !(4..=12).contains(&t.values.len()) {
        return Err(format!("a taste has 4 to 12 values, not {}", t.values.len()));
    }
    t.rules = t.rules.iter().map(|r| r.trim().trim_start_matches("- ").trim().to_owned()).filter(|r| !r.is_empty()).collect();
    if !(3..=6).contains(&t.rules.len()) {
        return Err(format!("a taste has 3 to 6 rules, not {}", t.rules.len()));
    }
    for r in &t.rules {
        if r.chars().count() > 130 || r.contains('\n') {
            return Err(format!("a rule is one line of at most 130 characters: {r:?}"));
        }
        if !r.chars().any(|c| c.is_ascii_digit()) {
            return Err(format!("every rule carries a number: {r:?}"));
        }
    }
    t.feels = t.feels.trim().to_owned();
    t.avoid = t.avoid.trim().to_owned();
    Ok(t)
}

// ---------- fonts ----------

/// Families anyone may use (open licences), as Beryl knows them.
const OPEN: &[&str] = &[
    "inter", "inter tight", "roboto", "roboto mono", "open sans", "lato", "montserrat", "poppins", "manrope", "dm sans", "dm serif display",
    "ibm plex sans", "ibm plex mono", "ibm plex serif", "source sans 3", "source serif 4", "work sans", "nunito", "nunito sans", "rubik",
    "space grotesk", "space mono", "jetbrains mono", "geist", "geist mono", "playfair display", "lora", "merriweather", "fraunces",
    "instrument serif", "instrument sans", "plus jakarta sans", "figtree", "outfit", "sora", "urbanist", "lexend", "noto sans", "noto serif",
    "libre baskerville", "eb garamond", "cormorant garamond", "fira sans", "fira code", "bricolage grotesque", "onest", "mona sans",
    "hubot sans", "jost", "archivo", "barlow", "karla", "raleway", "oswald", "bebas neue", "syne", "unbounded", "newsreader",
    "crimson pro", "spectral", "public sans", "albert sans", "red hat display", "red hat text", "be vietnam pro", "epilogue",
];

/// Common licensed families and the open face closest to each.
const SWAPS: &[(&str, &str)] = &[
    ("sf pro", "Inter"), ("-apple-system", "Inter"), ("blinkmacsystemfont", "Inter"), ("segoe ui", "Inter"), ("helvetica", "Inter"),
    ("arial", "Inter"), ("söhne", "Inter"), ("sohne", "Inter"), ("graphik", "Inter"), ("gt america", "Inter"), ("suisse", "Inter"),
    ("neue haas", "Inter"), ("haas grotesk", "Inter"), ("founders grotesk", "Inter"), ("untitled sans", "Inter"), ("circular", "Manrope"),
    ("aeonik", "Manrope"), ("proxima nova", "Montserrat"), ("gotham", "Montserrat"), ("avenir", "Nunito Sans"), ("futura", "Jost"),
    ("gt walsheim", "Plus Jakarta Sans"), ("tiempos", "Newsreader"), ("georgia", "Lora"), ("times", "Libre Baskerville"),
    ("canela", "Fraunces"), ("sf mono", "JetBrains Mono"), ("menlo", "JetBrains Mono"), ("consolas", "JetBrains Mono"),
    ("monaco", "JetBrains Mono"), ("courier", "Space Mono"), ("berkeley mono", "JetBrains Mono"), ("gt", "Inter"),
];

/// The open face to set `family` in, or `None` when it is open already.
pub fn open_face(family: &str) -> Option<String> {
    let f = family.trim().trim_matches(['"', '\'']).to_lowercase();
    // "Inter Variable", "Inter var": the same open family.
    let f = f.trim_end_matches(" variable").trim_end_matches(" var").trim_end_matches(" vf").to_owned();
    if f.is_empty() || f == "system-ui" || f == "sans-serif" || f == "serif" || f == "monospace" || OPEN.contains(&f.as_str()) {
        return None;
    }
    let mono = f.contains("mono") || f.contains("code");
    let serif = f.contains("serif") && !f.contains("sans");
    Some(
        SWAPS
            .iter()
            .find(|(k, _)| f.starts_with(k))
            .map(|(_, v)| (*v).to_owned())
            .unwrap_or_else(|| (if mono { "JetBrains Mono" } else if serif { "Newsreader" } else { "Inter" }).to_owned()),
    )
}

fn stack(face: &str) -> String {
    let f = face.to_lowercase();
    if ["system-ui", "sans-serif", "serif", "monospace", "ui-monospace", "ui-sans-serif", "ui-serif"].contains(&f.as_str()) {
        return if f.contains("sans") { f } else { format!("{f}, sans-serif") };
    }
    let tail = if f.contains("mono") || f.contains("code") {
        "ui-monospace, monospace"
    } else if ["lora", "newsreader", "fraunces", "baskerville", "garamond", "serif", "playfair", "merriweather", "spectral", "crimson"].iter().any(|s| f.contains(s)) && !f.contains("sans") {
        "Georgia, serif"
    } else {
        "system-ui, sans-serif"
    };
    format!("\"{face}\", {tail}")
}

// ---------- colour helpers ----------

fn rel_lum(c: [f64; 3]) -> f64 {
    let ch = |v: f64| {
        let s = v / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])
}

/// WCAG contrast ratio of two colours.
pub fn contrast(a: &str, b: &str) -> f64 {
    let (Some(a), Some(b)) = (rgb(a), rgb(b)) else { return 1.0 };
    let (x, y) = (rel_lum(a), rel_lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `a` mixed toward `b` by `t` (0–1), as hex.
pub fn mix(a: &str, b: &str, t: f64) -> String {
    match (rgb(a), rgb(b)) {
        (Some(a), Some(b)) => hex([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]),
        _ => a.to_owned(),
    }
}

fn is_dark(h: &str) -> bool {
    rgb(h).is_some_and(|c| rel_lum(c) < 0.2)
}

fn sat_of(h: &str) -> f64 {
    rgb(h).map(sat).unwrap_or(0.0)
}

fn round1(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") }
}

fn em(v: f64) -> String {
    if v.abs() < 0.0005 { "0".into() } else { format!("{:.3}em", v).replace("0.", ".") }
}

// ---------- drafting ----------

fn val(role: &str, value: impl Into<String>) -> TasteValue {
    TasteValue { role: role.into(), value: value.into() }
}

/// The roles a palette fills: ground, panel, ink, ink-soft, line, accent, accent-ink.
fn colour_roles(ground: &str, colours: &[(String, f64)]) -> Vec<TasteValue> {
    let mut out = vec![val("ground", ground)];
    let others: Vec<&(String, f64)> = colours.iter().filter(|(h, _)| h != ground).collect();
    // Ink: the colour that reads best on the ground (and covers something).
    let ink = others
        .iter()
        .filter(|(h, _)| contrast(h, ground) >= 4.5)
        .max_by(|a, b| (a.1.sqrt() * contrast(&a.0, ground)).total_cmp(&(b.1.sqrt() * contrast(&b.0, ground))))
        .map(|(h, _)| h.clone())
        .unwrap_or_else(|| if is_dark(ground) { "#f5f5f5".into() } else { "#111111".into() });
    let panel = others
        .iter()
        .filter(|(h, _)| *h != ink && contrast(h, ground) < 1.35 && sat_of(h) < 0.35)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h.clone());
    if let Some(p) = &panel {
        out.push(val("panel", p.clone()));
    }
    out.push(val("ink", ink.clone()));
    let soft = others
        .iter()
        .filter(|(h, _)| *h != ink && sat_of(h) < 0.3)
        .map(|(h, _)| (h, contrast(h, ground)))
        .filter(|(_, c)| (2.5..contrast(&ink, ground) - 0.5).contains(c))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h.to_string())
        .unwrap_or_else(|| mix(&ink, ground, 0.38));
    out.push(val("ink-soft", soft));
    out.push(val("line", mix(ground, &ink, if is_dark(ground) { 0.12 } else { 0.1 })));
    let accent = others
        .iter()
        .filter(|(h, s)| *h != ink && contrast(h, &ink) >= 1.3 && sat_of(h) >= 0.35 && *s >= 0.4 && contrast(h, ground) >= 1.6)
        .max_by(|a, b| (sat_of(&a.0) * a.1.sqrt()).total_cmp(&(sat_of(&b.0) * b.1.sqrt())))
        .map(|(h, _)| h.clone());
    if let Some(a) = accent {
        let on = if contrast("#ffffff", &a) >= contrast("#111111", &a) { "#ffffff" } else { "#111111" };
        out.push(val("accent", a));
        out.push(val("accent-ink", on));
    }
    out
}

fn feels_of(ground: &str, colours: &[(String, f64)], extra: &[&str]) -> String {
    let dark = is_dark(ground);
    let colourful: f64 = colours.iter().filter(|(h, _)| sat_of(h) >= 0.35).map(|(_, s)| s).sum();
    let mut parts = vec![
        if dark { "dark ground".to_owned() } else { "light ground".to_owned() },
        if colourful < 3.0 {
            "almost no colour".to_owned()
        } else if colourful < 15.0 {
            "colour used sparingly".to_owned()
        } else {
            "colour carries it".to_owned()
        },
    ];
    parts.extend(extra.iter().map(|s| (*s).to_owned()));
    parts.join("; ")
}

/// A taste from a picture's palette.
pub fn from_palette(name: &str, source: TasteSource, p: &Palette) -> Taste {
    let colours: Vec<(String, f64)> = p.colours.iter().map(|s| (s.hex.clone(), s.share)).collect();
    let ground = colours.first().map(|c| c.0.clone()).unwrap_or_else(|| "#ffffff".into());
    let mut values = colour_roles(&ground, &colours);
    values.push(val("sans", stack("Inter")));
    values.push(val("radius", "8px"));
    let t0 = Taste { values: values.clone(), ..Taste::default() };
    let ink = t0.v("ink", "#111111");
    let accent = t0.value("accent").map(str::to_owned);
    let ground_share = p.colours.first().map(|s| s.share).unwrap_or(0.0);
    let mut rules = vec![
        format!("Ground {ground} covers ≈{}% of the surface; ink {ink} at contrast {:.1}:1", round1(ground_share), contrast(&ink, &ground)),
        format!("Light {}% / dark {}% of the picture: keep that balance across a screen", p.light, p.dark),
    ];
    match &accent {
        Some(a) => {
            let share: f64 = p.colours.iter().filter(|s| &s.hex == a).map(|s| s.share).sum();
            rules.push(format!("One accent {a}, ≈{}% of the area at most, for actions and focus only", round1(share.clamp(1.0, 15.0))));
        }
        None => rules.push(format!("No accent: saturation stays under {}% everywhere", p.colours.iter().map(|s| s.sat).max().unwrap_or(0).max(10))),
    }
    let top3: Vec<String> = p.colours.iter().take(3).map(|s| s.hex.clone()).collect();
    if p.colours.len() <= 3 {
        rules.push(format!("Only {} colours ({}): add none; tints of them at most", top3.len(), top3.join(", ")));
    } else {
        let rest: f64 = p.colours.iter().skip(3).map(|s| s.share).sum();
        rules.push(format!("{} carry ≈{}%; every other colour together stays under {}%", top3.join(", "), round1(100.0 - rest), round1(rest.max(1.0).ceil())));
    }
    let mood = if p.colours.iter().map(|s| s.sat).max().unwrap_or(0) < 20 { "quiet" } else { "vivid" };
    Taste {
        id: String::new(),
        name: name.to_owned(),
        source,
        feels: feels_of(&ground, &colours, &[mood]),
        values,
        rules,
        swaps: vec![],
        avoid: if accent.is_some() {
            "a second accent; pure black or white where the picture has none; glassmorphism, backdrop blur or glows not present in the reference".into()
        } else {
            "saturated colour; pure black or white where the picture has none; glassmorphism, backdrop blur or glows not present in the reference".into()
        },
        palette: p.colours.clone(),
        type_scale: vec![],
        fonts: vec![],
        radii: vec![],
        shadows: vec![],
        motion: vec![],
        notes: vec![COMPARE.into(), "Type, radius and motion were not measured: the source is a picture. Inter at 8px radius stands in.".into()],
        board: None,
        active: false,
        updated: 0,
        by: None,
    }
}

fn hex_of(t: &Tally) -> Option<String> {
    let h = t.value.split_whitespace().next()?;
    rgb(h).map(hex)
}

/// A taste from what a page renders (and, when there is one, the palette of its first screen).
/// The skill's check-and-compare order (extract-taste, ibelick/skills, MIT), kept on every board.
pub const COMPARE: &str = "Check each piece against the source at 1:1, in this order: size and weight, line height and tracking, ink levels, hairlines and radii, spacing, states and timing.";

pub fn from_digest(name: &str, source: TasteSource, d: &Digest, shot: Option<&Palette>) -> Taste {
    // Colours by weight: fills by area, inks by characters.
    let fill_total: f64 = d.fill.iter().map(|t| t.weight).sum::<f64>().max(1.0);
    let ink_total: f64 = d.ink.iter().map(|t| t.weight).sum::<f64>().max(1.0);
    let mut colours: Vec<(String, f64)> = Vec::new();
    let mut add = |h: String, s: f64| {
        if let Some(e) = colours.iter_mut().find(|(x, _)| contrast(x, &h) < 1.04) {
            e.1 += s;
        } else {
            colours.push((h, s));
        }
    };
    for t in &d.fill {
        if !t.value.contains('@')
            && let Some(h) = hex_of(t)
        {
            add(h, t.weight / fill_total * 80.0);
        }
    }
    for t in &d.ink {
        if let Some(h) = hex_of(t) {
            add(h, t.weight / ink_total * 20.0);
        }
    }
    colours.sort_by(|a, b| b.1.total_cmp(&a.1));
    let ground = d
        .background
        .as_deref()
        .and_then(|b| rgb(b).map(hex))
        .or_else(|| colours.first().map(|c| c.0.clone()))
        .unwrap_or_else(|| "#ffffff".into());
    let mut values = colour_roles(&ground, &colours);
    // Text styles, by characters.
    let mut types = d.types.clone();
    types.retain(|t| t.size > 0.0 && !t.family.is_empty());
    let body = types.iter().max_by(|a, b| a.chars.total_cmp(&b.chars)).cloned().unwrap_or_default();
    let display = types.iter().filter(|t| t.size >= body.size * 1.5).max_by(|a, b| a.size.total_cmp(&b.size)).cloned();
    let mut fonts: Vec<FontUse> = Vec::new();
    for t in &types {
        match fonts.iter_mut().find(|f| f.family.eq_ignore_ascii_case(&t.family)) {
            Some(f) => {
                if !f.weights.contains(&t.weight) {
                    f.weights.push(t.weight);
                }
            }
            None => fonts.push(FontUse { family: t.family.clone(), swap: open_face(&t.family), weights: vec![t.weight] }),
        }
    }
    for f in &mut fonts {
        f.weights.sort_unstable();
    }
    fonts.truncate(3);
    let face = |fam: &str| fonts.iter().find(|f| f.family.eq_ignore_ascii_case(fam)).map(|f| f.face()).unwrap_or_else(|| "Inter".into());
    let sans = if body.family.is_empty() { "Inter".to_owned() } else { face(&body.family) };
    values.push(val("sans", stack(&sans)));
    if let Some(dsp) = &display
        && !dsp.family.eq_ignore_ascii_case(&body.family)
    {
        values.push(val("display", stack(&face(&dsp.family))));
    }
    if let Some(m) = types.iter().find(|t| t.family.to_lowercase().contains("mono") || t.tag == "code" || t.tag == "pre") {
        values.push(val("mono", stack(&face(&m.family))));
    }
    let radius = d.radius.iter().find(|r| !r.value.contains('%') && !r.value.starts_with("9999")).map(|r| r.value.split_whitespace().next().unwrap_or("0").to_owned());
    if let Some(r) = &radius {
        values.push(val("radius", r.clone()));
    }
    let ease = d.transitions.first().map(|t| ease_of(&t.value));
    if let Some(e) = &ease {
        values.push(val("ease", e.clone()));
    }
    values.truncate(12);
    // The type scale, largest first, one style per size.
    let mut scale: Vec<TasteType> = Vec::new();
    let mut by_size = types.clone();
    by_size.sort_by(|a, b| b.size.total_cmp(&a.size).then(b.chars.total_cmp(&a.chars)));
    for t in by_size {
        if scale.iter().any(|s| (s.size - t.size).abs() < 0.5) || scale.len() >= 7 {
            continue;
        }
        scale.push(TasteType { role: String::new(), family: face(&t.family), size: t.size, line: t.line, weight: t.weight, tracking: t.tracking, upper: t.upper });
    }
    let n = scale.len();
    for (i, s) in scale.iter_mut().enumerate() {
        s.role = if (s.size - body.size).abs() < 0.5 {
            "body".into()
        } else if s.size > body.size {
            if i == 0 && s.size >= body.size * 2.0 { "display".into() } else { "heading".into() }
        } else if s.upper {
            "label".into()
        } else {
            "small".into()
        };
        if i + 1 == n && s.role == "heading" {
            s.role = "subhead".into();
        }
    }
    let t0 = Taste { values: values.clone(), ..Taste::default() };
    let ink = t0.v("ink", "#111111");
    let soft = t0.v("ink-soft", &ink);
    let mut rules = vec![format!("Ink {ink} / {soft} on {ground}{}", t0.value("panel").map(|p| format!("; panels {p}")).unwrap_or_default())];
    let largest = types.iter().filter(|t| t.size > body.size + 0.5).max_by(|a, b| a.size.total_cmp(&b.size)).cloned();
    if !types.is_empty() && largest.is_none() {
        rules.push(format!(
            "One text size: {}/{} at {}, tracking {}; hierarchy by weight and ink, not size",
            round1(body.size),
            round1(body.size * if body.line > 0.0 { body.line } else { 1.5 }),
            body.weight,
            em(body.tracking)
        ));
    } else if let Some(dsp) = display.as_ref().or(largest.as_ref()) {
        rules.push(format!(
            "Headings {} at {}/{}, tracking {}; body {}/{} at {}",
            dsp.weight,
            round1(dsp.size),
            round1(dsp.size * if dsp.line > 0.0 { dsp.line } else { 1.2 }),
            em(dsp.tracking),
            round1(body.size),
            round1(body.size * if body.line > 0.0 { body.line } else { 1.5 }),
            body.weight
        ));
    }
    let line = d.lines.first().map(|l| l.value.clone());
    match (&line, &radius) {
        (Some(l), Some(r)) => rules.push(format!("Hairlines {l}; radius {r} on controls")),
        (Some(l), None) => rules.push(format!("Hairlines {l}; square corners (radius 0)")),
        (None, Some(r)) => rules.push(format!("No borders: surfaces part by fill; radius {r}")),
        (None, None) => rules.push("No borders and square corners (radius 0): surfaces part by fill".into()),
    }
    let steps: Vec<String> = {
        let mut v: Vec<f64> = d.spacing.iter().filter_map(|t| t.value.trim_end_matches("px").parse::<f64>().ok()).filter(|v| *v >= 4.0).take(6).collect();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v.iter().map(|x| round1(*x)).collect()
    };
    if steps.len() >= 2 {
        rules.push(format!("Spacing steps {} px; sections ≈3× the gap inside them", steps.join(" / ")));
    }
    if let Some(e) = &ease {
        rules.push(format!("Hover and press: colour only, {e}; nothing moves more than 2px"));
    } else {
        rules.push("No transitions measured: state changes are instant (0ms)".into());
    }
    if let Some(a) = t0.value("accent")
        && rules.len() < 6
    {
        rules.push(format!("One accent {a}, on actions and focus only; ≤10% of a screen"));
    }
    rules.truncate(6);
    let max_weight = d.types.iter().map(|t| t.weight).max().unwrap_or(400);
    let shadows: Vec<String> = d.shadow.iter().take(3).map(|s| s.value.clone()).collect();
    let mut avoid: Vec<String> = Vec::new();
    if shadows.is_empty() {
        avoid.push("drop shadows".into());
    }
    if max_weight <= 500 {
        avoid.push(format!("weights above {max_weight}"));
    }
    if t0.value("accent").is_none() {
        avoid.push("saturated colour outside status".into());
    } else {
        avoid.push("a second accent".into());
    }
    if radius.is_none() {
        avoid.push("rounded corners".into());
    }
    let density = if steps.first().and_then(|s| s.parse::<f64>().ok()).unwrap_or(16.0) <= 8.0 { "dense" } else { "airy" };
    let motion_word = if ease.is_some() { "motion you barely notice" } else { "still" };
    let mut swaps: Vec<String> = fonts.iter().filter_map(|f| f.swap.as_ref().map(|s| format!("{} → {s} (open licence)", f.family))).collect();
    if swaps.is_empty() {
        swaps.push("none".into());
    }
    let mut notes = vec![COMPARE.to_owned()];
    if d.drawn >= 15.0 {
        notes.push(format!("{}% of the first screen is canvas, video or iframes: its colours come from the screenshot only.", d.drawn.round()));
    }
    if d.types.is_empty() {
        notes.push("No text rendered: type was not measured.".into());
    }
    let mut palette: Vec<Swatch> = match shot {
        Some(p) if !p.colours.is_empty() => p.colours.clone(),
        _ => {
            let total: f64 = colours.iter().map(|c| c.1).sum::<f64>().max(1.0);
            colours
                .iter()
                .take(10)
                .filter_map(|(h, s)| {
                    let c = rgb(h)?;
                    Some(Swatch { hex: h.clone(), share: (s / total * 1000.0).round() / 10.0, lum: (lum(c) / 2.55).round() as u8, sat: (sat(c) * 100.0).round() as u8 })
                })
                .collect()
        }
    };
    palette.retain(|s| s.share >= 0.3);
    Taste {
        id: String::new(),
        name: name.to_owned(),
        source,
        feels: feels_of(&ground, &colours, &[density, motion_word]),
        values,
        rules,
        swaps,
        avoid: avoid.join(", "),
        palette,
        type_scale: scale,
        fonts,
        radii: d.radius.iter().take(4).map(|r| r.value.clone()).collect(),
        shadows,
        motion: d.transitions.iter().take(3).map(|t| t.value.clone()).chain(d.animations.iter().take(2).map(|a| a.value.clone())).collect(),
        notes,
        board: None,
        active: false,
        updated: 0,
        by: None,
    }
}

/// A taste from a video's stills and rhythm.
pub fn from_video(name: &str, source: TasteSource, p: &Palette, v: &VideoStats) -> Taste {
    let mut t = from_palette(name, source, p);
    let shots = v.cuts.len() + 1;
    let avg = if shots > 0 { v.seconds / shots as f64 } else { v.seconds };
    t.rules.truncate(4);
    t.rules.push(format!("{} cuts in {}s: a shot lasts ≈{}s; motion level {}/100", v.cuts.len(), round1(v.seconds), round1(avg), v.motion.round()));
    t.motion = vec![format!("cut every ≈{}s", round1(avg))];
    let pace = if avg < 1.5 { "fast cuts" } else if avg < 4.0 { "steady cuts" } else { "long, slow shots" };
    t.feels = format!("{}; {pace}", t.feels);
    t.notes = vec![COMPARE.into(), "Type and radius were not measured: the source is a video. Inter at 8px radius stands in.".into()];
    t
}

// ---------- tokens and context ----------

/// The taste's values as a token group (`taste-<slug>`), so frames can use `var(--<slug>-ink)`.
pub fn tokens(t: &Taste) -> Vec<Token> {
    let s = t.slug();
    t.values
        .iter()
        .map(|v| {
            let kind = if rgb(&v.value).is_some() && v.value.starts_with('#') {
                TokenKind::Color
            } else if ["sans", "display", "mono"].contains(&v.role.as_str()) {
                TokenKind::Font
            } else if v.role == "radius" {
                TokenKind::Dimension
            } else {
                TokenKind::Other
            };
            Token {
                name: format!("{s}-{}", v.role),
                kind,
                light: v.value.clone(),
                dark: None,
                modes: Default::default(),
                typography: None,
                group: Some(format!("taste-{s}")),
                description: Some(format!("{} · {}", t.name, v.role)),
                updated: 0,
                by: None,
            }
        })
        .collect()
}

/// About fifteen lines an agent reads before designing in the taste.
pub fn context_lines(t: &Taste) -> Vec<String> {
    let s = t.slug();
    let mut out = vec![format!("Taste \"{}\" ({}{}): design in it.", t.name, kind_word(t.source.kind), if t.source.label.is_empty() { String::new() } else { format!(" {}", t.source.label) })];
    if !t.feels.is_empty() {
        out.push(format!("Feels: {}", t.feels));
    }
    out.push(format!("Values (var(--{s}-<role>)): {}", t.values.iter().map(|v| format!("{} {}", v.role, v.value)).collect::<Vec<_>>().join(" · ")));
    out.push("Rules:".into());
    out.extend(t.rules.iter().map(|r| format!("- {r}")));
    if !t.swaps.is_empty() && t.swaps != ["none"] {
        out.push(format!("Swaps: {}", t.swaps.join("; ")));
    }
    if !t.avoid.is_empty() {
        out.push(format!("Avoid: {}", t.avoid));
    }
    out
}

fn kind_word(k: SourceKind) -> &'static str {
    match k {
        SourceKind::Image => "from an image",
        SourceKind::Url => "from",
        SourceKind::Video => "from a video",
        SourceKind::Frame => "from the frame",
    }
}

// ---------- the board ----------

/// One piece of a board: a frame of `w`×`h` filled with `html`.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub name: String,
    pub w: f64,
    pub h: f64,
    pub ground: String,
    pub html: String,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Original copy in a neutral voice: never the source's words.
const HEAD: &str = "Everything you need, nothing you don't";
const BODY: &str = "Plan the week, share it with the people who need it, and get on with the work.";

/// The board's pieces, in reading order (Palette, Fonts, Type scale, Signature, elements,
/// Application), each built only from the taste's values and measurements.
pub fn board(t: &Taste) -> Vec<Piece> {
    let ground = t.v("ground", "#ffffff");
    let ink = t.v("ink", "#111111");
    let soft = t.v("ink-soft", &mix(&ink, &ground, 0.4));
    let line = t.v("line", &mix(&ground, &ink, 0.12));
    let panel = t.v("panel", &mix(&ground, &ink, 0.04));
    let accent = t.v("accent", &ink);
    let on_accent = t.v("accent-ink", if is_dark(&accent) { "#ffffff" } else { "#111111" });
    let sans = t.v("sans", "\"Inter\", system-ui, sans-serif");
    let display = t.v("display", &sans);
    let radius = t.v("radius", "8px");
    let ease = t.v("ease", "160ms ease-out");
    let font = |f: &str| esc(f);
    let canvas = if is_dark(&ground) { "#141414" } else { "#f4f4f2" };
    let card_ink = if is_dark(canvas) { "#ededed" } else { "#1a1a1a" };
    let card_soft = if is_dark(canvas) { "#8a8a8a" } else { "#6b6b6b" };
    let label = |s: &str| format!(r#"<p style="margin: 0; font: 500 11px/1.4 &quot;Inter&quot;, system-ui, sans-serif; color: {card_soft}; letter-spacing: .02em">{}</p>"#, esc(s));
    let mut pieces = Vec::new();

    // Palette: one strip, each band as wide as its share; below, hex, role and share.
    let roles = |h: &str| t.values.iter().filter(|v| v.value.eq_ignore_ascii_case(h)).map(|v| v.role.clone()).collect::<Vec<_>>().join(", ");
    let colours: Vec<&Swatch> = t.palette.iter().take(8).collect();
    let bands: String = colours.iter().map(|s| format!(r#"<div style="flex: {} 1 0; min-width: 6px; background: {}"></div>"#, s.share.max(0.5), s.hex)).collect();
    let keys: String = colours
        .iter()
        .map(|s| {
            let r = roles(&s.hex);
            format!(
                r#"<div style="display: flex; align-items: center; gap: 10px"><div style="width: 14px; height: 14px; border-radius: 4px; background: {h}; box-shadow: inset 0 0 0 1px rgba(127,127,127,.25)"></div><p style="margin: 0; width: 72px; font: 500 12px/1.3 &quot;JetBrains Mono&quot;, ui-monospace, monospace; color: {card_ink}">{h}</p><p style="margin: 0; flex: 1; font: 400 12px/1.3 &quot;Inter&quot;, system-ui, sans-serif; color: {card_soft}">{r}</p><p style="margin: 0; font: 400 12px/1.3 &quot;Inter&quot;, system-ui, sans-serif; color: {card_soft}">{s}%</p></div>"#,
                h = s.hex,
                r = if r.is_empty() { "—".into() } else { esc(&r) },
                s = round1(s.share)
            )
        })
        .collect();
    let ph = 96.0 + 24.0 * colours.len() as f64 + 96.0;
    pieces.push(Piece {
        name: format!("Palette · {}", t.name),
        w: 560.0,
        h: ph,
        ground: canvas.into(),
        html: format!(
            r#"<div style="display: flex; flex-direction: column; gap: 16px; padding: 24px">{}<div style="display: flex; height: 96px; border-radius: 10px; overflow: hidden">{bands}</div><div style="display: flex; flex-direction: column; gap: 10px">{keys}</div></div>"#,
            label(&format!("Palette · {} colours by share", colours.len()))
        ),
    });

    // Fonts: one specimen per family, set in its face.
    if !t.fonts.is_empty() {
        let specs: String = t
            .fonts
            .iter()
            .map(|f| {
                let face = f.face();
                let weights: String = f
                    .weights
                    .iter()
                    .map(|w| format!(r#"<p style="margin: 0; font: {w} 15px/1.4 {}; color: {card_ink}">{} {w} — {}</p>"#, font(&stack(&face)), weight_name(*w), use_of(t, &face, *w)))
                    .collect();
                let swap = f.swap.as_ref().map(|s| format!("{} → {s}, the closest open face", f.family)).unwrap_or_else(|| format!("{} (open licence)", f.family));
                format!(
                    r#"<div style="display: flex; flex-direction: column; gap: 8px; padding-bottom: 8px"><div style="display: flex; align-items: baseline; gap: 16px"><p style="margin: 0; font: 500 64px/1 {st}; color: {card_ink}">Aa</p><p style="margin: 0; font: 400 13px/1.5 {st}; color: {card_soft}">ABCDEFGHIJKLMNOPQRSTUVWXYZ<br>abcdefghijklmnopqrstuvwxyz 0123456789</p></div>{weights}{}</div>"#,
                    label(&swap),
                    st = font(&stack(&face))
                )
            })
            .collect();
        pieces.push(Piece {
            name: format!("Fonts · {}", t.name),
            w: 560.0,
            h: 72.0 + t.fonts.iter().map(|f| 120.0 + 22.0 * f.weights.len() as f64).sum::<f64>(),
            ground: canvas.into(),
            html: format!(r#"<div style="display: flex; flex-direction: column; gap: 20px; padding: 24px">{}{specs}</div>"#, label("Fonts")),
        });
    }

    // Type scale: every style, largest first, a line of real copy at its real size.
    if !t.type_scale.is_empty() {
        let rows: String = t
            .type_scale
            .iter()
            .map(|s| {
                let size = s.size.min(72.0);
                let lh = if s.line > 0.0 { round1(s.line) } else { "1.2".into() };
                let copy = if s.size >= 28.0 { "Make the hard part easy" } else if s.upper { "SECTION LABEL" } else { BODY };
                format!(
                    r#"<div style="display: flex; flex-direction: column; gap: 6px">{}<p style="margin: 0; font: {w} {sz}px/{lh} {f}; letter-spacing: {tr}; color: {ink}; {up}">{copy}</p></div>"#,
                    label(&format!("{} · {} · {}/{} · {}", s.role, s.weight, round1(s.size), if s.line > 0.0 { round1(s.size * s.line) } else { "normal".into() }, em(s.tracking))),
                    w = s.weight,
                    sz = round1(size),
                    f = font(&stack(&s.family)),
                    tr = em(s.tracking),
                    up = if s.upper { "text-transform: uppercase" } else { "" },
                )
            })
            .collect();
        pieces.push(Piece {
            name: format!("Type scale · {}", t.name),
            w: 640.0,
            // Label, gap, and the copy's lines at its size (≈0.52 em a character across 592 px).
            h: 56.0
                + t.type_scale
                    .iter()
                    .map(|s| {
                        let size = s.size.min(72.0);
                        let chars = if s.size >= 28.0 { 23.0 } else if s.upper { 13.0 } else { BODY.len() as f64 };
                        let lines = (chars * size * 0.56 / 592.0).ceil().max(1.0);
                        44.0 + lines * size * if s.line > 0.0 { s.line.max(1.0) } else { 1.25 }
                    })
                    .sum::<f64>(),
            ground: ground.clone(),
            html: format!(r#"<div style="display: flex; flex-direction: column; gap: 22px; padding: 24px">{rows}</div>"#),
        });
    }

    let heading = t.type_scale.iter().find(|s| s.role == "display" || s.role == "heading");
    let hw = heading.map(|h| h.weight).unwrap_or(600);
    let hs = heading.map(|h| h.size.clamp(36.0, 64.0)).unwrap_or(48.0);
    let htr = heading.map(|h| em(h.tracking)).unwrap_or_else(|| "-.02em".into());
    let body = t.type_scale.iter().find(|s| s.role == "body");
    let bs = body.map(|b| b.size).unwrap_or(16.0);
    let bw = body.map(|b| b.weight).unwrap_or(400);
    let shadow = t.shadows.first().cloned().unwrap_or_else(|| "none".into());
    let button = |bg: &str, fg: &str, extra: &str| {
        format!(r#"<div style="display: flex; align-items: center; justify-content: center; height: 40px; padding: 0 18px; border-radius: {radius}; background: {bg}; color: {fg}; font: 500 14px/1 {}; transition: all {ease}; {extra}">Get started</div>"#, font(&sans))
    };

    // Signature: the moment people remember, redrawn.
    match t.source.kind {
        SourceKind::Url | SourceKind::Frame => {
            let tiles: String = (0..3)
                .map(|i| {
                    let w = [64, 44, 80][i];
                    format!(r#"<div style="display: flex; flex-direction: column; gap: 8px; flex: 1; padding: 16px; border-radius: {radius}; background: {ground}; box-shadow: inset 0 0 0 1px {line}"><div style="height: 8px; width: {w}%; border-radius: 4px; background: {soft}; opacity: .5"></div><div style="height: 22px; width: 50%; border-radius: 4px; background: {}"></div></div>"#, if i == 1 { accent.clone() } else { ink.clone() })
                })
                .collect();
            pieces.push(Piece {
                name: format!("Signature · {}", t.name),
                w: 880.0,
                h: 560.0,
                ground: ground.clone(),
                html: format!(
                    r#"<div style="display: flex; flex-direction: column; gap: 40px; padding: 64px 56px"><div style="display: flex; flex-direction: column; gap: 18px; max-width: 560px"><p style="margin: 0; font: {hw} {hs}px/1.05 {d}; letter-spacing: {htr}; color: {ink}">{HEAD}</p><p style="margin: 0; font: {bw} {bs}px/1.55 {s}; color: {soft}">{BODY}</p><div style="display: flex; gap: 12px">{b1}{b2}</div></div><div style="display: flex; gap: 12px; padding: 16px; border-radius: {radius}; background: {panel}; box-shadow: {shadow}, inset 0 0 0 1px {line}">{tiles}</div></div>"#,
                    d = font(&display),
                    s = font(&sans),
                    b1 = button(&accent, &on_accent, ""),
                    b2 = button("transparent", &ink, &format!("box-shadow: inset 0 0 0 1px {line}")),
                ),
            });
        }
        SourceKind::Image | SourceKind::Video => {
            // A colour field in the picture's proportions and light.
            let stops: Vec<String> = {
                let mut acc = 0.0;
                let total: f64 = t.palette.iter().map(|s| s.share).sum::<f64>().max(1.0);
                let mut by_lum: Vec<&Swatch> = t.palette.iter().collect();
                by_lum.sort_by_key(|s| s.lum);
                by_lum
                    .iter()
                    .map(|s| {
                        let from = acc;
                        acc += s.share / total * 100.0;
                        format!("{} {}% {}%", s.hex, round1(from), round1(acc))
                    })
                    .collect()
            };
            let glow = t.value("accent").map(|a| format!("radial-gradient(60% 50% at 72% 30%, {a}cc 0%, {a}00 70%), ")).unwrap_or_default();
            pieces.push(Piece {
                name: format!("Signature · {}", t.name),
                w: 720.0,
                h: 440.0,
                ground: ground.clone(),
                html: format!(
                    r#"<div style="position: relative; height: 440px; background: {glow}linear-gradient(170deg, {}); overflow: hidden"><div style="position: absolute; left: 8%; bottom: 12%; width: 44%; height: 38%; border-radius: {radius}; background: {ground}; opacity: .92; box-shadow: 0 24px 60px rgba(0,0,0,.25)"></div><div style="position: absolute; left: 12%; bottom: 30%; width: 28%; height: 10px; border-radius: 5px; background: {ink}"></div><div style="position: absolute; left: 12%; bottom: 22%; width: 20%; height: 8px; border-radius: 4px; background: {soft}"></div></div>"#,
                    stops.join(", ")
                ),
            });
        }
    }

    // Elements with their states, or the picture's marks.
    match t.source.kind {
        SourceKind::Url | SourceKind::Frame => {
            let hover = mix(&accent, &ink, 0.12);
            let press = mix(&accent, &ink, 0.22);
            let states: String = [("Rest", button(&accent, &on_accent, "")), ("Hover", button(&hover, &on_accent, "")), ("Press", button(&press, &on_accent, "transform: translateY(1px)")), ("Focus", button(&accent, &on_accent, &format!("box-shadow: 0 0 0 2px {ground}, 0 0 0 4px {accent}"))), ("Disabled", button(&mix(&accent, &ground, 0.55), &mix(&on_accent, &ground, 0.25), "cursor: not-allowed"))]
                .iter()
                .map(|(n, b)| format!(r#"<div style="display: flex; flex-direction: column; align-items: center; gap: 10px">{b}<p style="margin: 0; font: 400 11px/1 {}; color: {soft}">{n}</p></div>"#, font(&sans)))
                .collect();
            pieces.push(Piece {
                name: format!("Button · primary, rest hover press focus disabled · {}", t.name),
                w: 740.0,
                h: 140.0,
                ground: ground.clone(),
                html: format!(r#"<div style="display: flex; justify-content: center; gap: 20px; padding: 40px 24px">{states}</div>"#),
            });
            let field = |focus: bool| {
                format!(
                    r#"<div style="display: flex; flex-direction: column; gap: 6px; flex: 1"><p style="margin: 0; font: 500 12px/1.3 {s}; color: {soft}">Email</p><div style="display: flex; align-items: center; height: 40px; padding: 0 12px; border-radius: {radius}; background: {ground}; box-shadow: inset 0 0 0 1px {}; font: 400 14px/1 {s}; color: {}">{}</div></div>"#,
                    if focus { accent.clone() } else { line.clone() },
                    if focus { ink.clone() } else { soft.clone() },
                    if focus { "ada@studio.dev" } else { "you@company.com" },
                    s = font(&sans)
                )
            };
            pieces.push(Piece {
                name: format!("Input · rest and focus · {}", t.name),
                w: 520.0,
                h: 132.0,
                ground: ground.clone(),
                html: format!(r#"<div style="display: flex; gap: 16px; padding: 32px 24px">{}{}</div>"#, field(false), field(true)),
            });
            let mut corners: Vec<String> = t.radii.iter().take(3).cloned().collect();
            if corners.is_empty() {
                corners.push(radius.clone());
            }
            let mut depth: Vec<String> = t.shadows.iter().take(2).cloned().collect();
            if depth.is_empty() {
                depth.push(format!("inset 0 0 0 1px {line}"));
            }
            let tiles: String = corners
                .iter()
                .map(|r| format!(r#"<div style="width: 88px; height: 88px; border-radius: {}; background: {panel}; box-shadow: inset 0 0 0 1px {line}"></div>"#, esc(r)))
                .chain(depth.iter().map(|d| format!(r#"<div style="width: 88px; height: 88px; border-radius: {radius}; background: {ground}; box-shadow: {}"></div>"#, esc(d))))
                .collect();
            pieces.push(Piece {
                name: format!("Corners and depth · {}", t.name),
                w: 560.0,
                h: 152.0,
                ground: ground.clone(),
                html: format!(r#"<div style="display: flex; flex-wrap: wrap; gap: 16px; padding: 32px 24px">{tiles}</div>"#),
            });
        }
        SourceKind::Image | SourceKind::Video => {
            let mut ramp: Vec<&Swatch> = t.palette.iter().collect();
            ramp.sort_by_key(|s| s.lum);
            let cells: String = ramp.iter().map(|s| format!(r#"<div style="flex: 1; height: 120px; background: {}"></div>"#, s.hex)).collect();
            pieces.push(Piece {
                name: format!("Light · dark to light · {}", t.name),
                w: 560.0,
                h: 168.0,
                ground: ground.clone(),
                html: format!(r#"<div style="display: flex; padding: 24px"><div style="display: flex; flex: 1; border-radius: {radius}; overflow: hidden">{cells}</div></div>"#),
            });
            let pair = |fg: &str, bg: &str| {
                format!(
                    r#"<div style="display: flex; flex-direction: column; justify-content: flex-end; gap: 4px; flex: 1; height: 120px; padding: 16px; border-radius: {radius}; background: {bg}"><p style="margin: 0; font: 600 28px/1 {s}; color: {fg}">Aa</p><p style="margin: 0; font: 400 12px/1.3 {s}; color: {fg}">{:.1}:1</p></div>"#,
                    contrast(fg, bg),
                    s = font(&sans)
                )
            };
            pieces.push(Piece {
                name: format!("Pairs · ink on ground · {}", t.name),
                w: 560.0,
                h: 168.0,
                ground: canvas.into(),
                html: format!(r#"<div style="display: flex; gap: 12px; padding: 24px">{}{}{}</div>"#, pair(&ink, &ground), pair(&ground, &ink), pair(&on_accent, &accent)),
            });
        }
    }
    if t.source.kind == SourceKind::Video {
        // Rhythm: the stills, in order.
        let stills: String = t
            .motion
            .first()
            .map(|_| {
                t.palette
                    .iter()
                    .take(6)
                    .map(|s| format!(r#"<div style="flex: {} 1 0; height: 72px; background: {}"></div>"#, s.share.max(2.0), s.hex))
                    .collect()
            })
            .unwrap_or_default();
        pieces.push(Piece {
            name: format!("Rhythm · {} · {}", t.motion.first().cloned().unwrap_or_default(), t.name),
            w: 560.0,
            h: 120.0,
            ground: canvas.into(),
            html: format!(r#"<div style="display: flex; gap: 3px; padding: 24px">{stills}</div>"#),
        });
    }

    // Motion: the taste's ease playing in loops (built-in motions, D-160). Still on the canvas until
    // the frame is selected.
    {
        let (dur, timing) = ease.split_once(' ').unwrap_or((ease.as_str(), "ease-out"));
        let ms = dur.strip_suffix("ms").and_then(|d| d.trim().parse::<f64>().ok()).unwrap_or(160.0).clamp(80.0, 900.0);
        let timing = timing.trim();
        let demo = |title: &str, inner: String| {
            format!(r#"<div style="display: flex; flex-direction: column; gap: 10px; flex: 1 1 0; min-width: 0">{}<div style="display: flex; align-items: center; justify-content: center; height: 96px; border-radius: {radius}; background: {panel}; box-shadow: inset 0 0 0 1px {line}; overflow: hidden">{inner}</div></div>"#, label(title))
        };
        let entrance = demo(
            "Entrance",
            format!(r#"<div style="width: 96px; height: 48px; border-radius: {radius}; background: {ground}; box-shadow: inset 0 0 0 1px {line}; animation: rise {}ms {timing} infinite both"></div>"#, (ms * 8.0).round()),
        );
        let press = demo(
            "Press",
            format!(r#"<div style="display: flex; align-items: center; height: 36px; padding: 0 16px; border-radius: {radius}; background: {accent}; color: {on_accent}; font: 500 13px/1 {}; animation: pulse {}ms {timing} infinite both">Save</div>"#, font(&sans), (ms * 6.0).round()),
        );
        let progress = demo(
            "Progress",
            format!(r#"<div style="width: 70%; height: 6px; border-radius: 3px; background: {line}; overflow: hidden"><div style="height: 100%; background: {accent}; transform-origin: left; animation: bar {}ms {timing} infinite both"></div></div>"#, (ms * 10.0).round()),
        );
        let loading = demo(
            "Loading",
            format!(r#"<div style="width: 70%; height: 12px; border-radius: 6px; background: linear-gradient(90deg, {line} 0%, {panel} 50%, {line} 100%); background-size: 200% 100%; animation: shimmer {}ms linear infinite"></div>"#, (ms * 9.0).round()),
        );
        let note = if t.motion.is_empty() { String::new() } else { format!(" · {}", t.motion.join(" · ")) };
        pieces.push(Piece {
            name: format!("Motion · {} · {}", ease, t.name),
            w: 640.0,
            h: 196.0,
            ground: canvas.into(),
            html: format!(
                r#"<div style="display: flex; flex-direction: column; gap: 16px; padding: 24px">{}<div style="display: flex; gap: 12px">{entrance}{press}{progress}{loading}</div></div>"#,
                label(&format!("Ease {ease}{note}. Select the frame to play."))
            ),
        });
    }

    // Application: the taste somewhere the source never went, from values and rules only.
    let toggle = |on: bool| {
        format!(
            r#"<div style="display: flex; align-items: center; width: 36px; height: 20px; padding: 2px; border-radius: 10px; background: {}; justify-content: {}"><div style="width: 16px; height: 16px; border-radius: 8px; background: {}"></div></div>"#,
            if on { accent.clone() } else { line.clone() },
            if on { "flex-end" } else { "flex-start" },
            if on { on_accent.clone() } else { ground.clone() }
        )
    };
    let row = |title: &str, sub: &str, on: bool| {
        format!(
            r#"<div style="display: flex; align-items: center; gap: 16px; padding: 14px 0; box-shadow: inset 0 -1px 0 {line}"><div style="display: flex; flex-direction: column; gap: 2px; flex: 1"><p style="margin: 0; font: 500 14px/1.3 {s}; color: {ink}">{title}</p><p style="margin: 0; font: 400 13px/1.4 {s}; color: {soft}">{sub}</p></div>{}</div>"#,
            toggle(on),
            s = font(&sans)
        )
    };
    pieces.push(Piece {
        name: format!("Application · notification settings · {}", t.name),
        w: 520.0,
        h: 340.0,
        ground: ground.clone(),
        html: format!(
            r#"<div style="display: flex; flex-direction: column; gap: 4px; margin: 24px; padding: 24px; border-radius: {radius}; background: {panel}; box-shadow: inset 0 0 0 1px {line}"><p style="margin: 0 0 8px; font: {hw} 20px/1.2 {d}; letter-spacing: {htr}; color: {ink}">Notifications</p>{}{}{}<div style="display: flex; justify-content: flex-end; padding-top: 16px">{}</div></div>"#,
            row("Weekly summary", "Every Monday at 9:00", true),
            row("Mentions", "When someone names you", true),
            row("Product news", "A few times a year", false),
            button(&accent, &on_accent, ""),
            d = font(&display)
        ),
    });
    pieces
}

/// `opacity 0.15s cubic-bezier(.25, .46, .45, .94)` (a digest's transition) as `150ms cubic-bezier(…)`.
fn ease_of(v: &str) -> String {
    let rest = v.split_once(' ').map(|(_, r)| r).unwrap_or(v).trim();
    let (dur, timing) = rest.split_once(' ').unwrap_or((rest, "ease"));
    let ms = if let Some(s) = dur.strip_suffix("ms") {
        s.parse::<f64>().ok()
    } else {
        dur.strip_suffix('s').and_then(|s| s.parse::<f64>().ok()).map(|s| s * 1000.0)
    };
    match ms {
        Some(ms) => format!("{}ms {}", ms.round(), timing.trim()),
        None => rest.to_owned(),
    }
}

fn weight_name(w: u16) -> &'static str {
    match w {
        0..=150 => "Thin",
        151..=250 => "Extra light",
        251..=350 => "Light",
        351..=450 => "Regular",
        451..=550 => "Medium",
        551..=650 => "Semibold",
        651..=750 => "Bold",
        _ => "Black",
    }
}

fn use_of(t: &Taste, face: &str, w: u16) -> String {
    let roles: Vec<&str> = t.type_scale.iter().filter(|s| s.weight == w && s.family.eq_ignore_ascii_case(face)).map(|s| s.role.as_str()).collect();
    if roles.is_empty() { "in use".into() } else { roles.join(", ") }
}

/// Lays pieces out in rows no wider than `max`, `gap` apart, from (`x`, `y`).
pub fn pack(pieces: &[Piece], x: f64, y: f64, max: f64, gap: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let (mut cx, mut cy, mut row_h) = (x, y, 0.0f64);
    for p in pieces {
        if cx > x && cx + p.w > x + max {
            cx = x;
            cy += row_h + gap;
            row_h = 0.0;
        }
        out.push((cx, cy));
        cx += p.w + gap;
        row_h = row_h.max(p.h);
    }
    out
}

// ---------- DESIGN.md ----------

/// What DESIGN.md is written from.
pub struct DesignMdInput<'a> {
    pub project: &'a str,
    pub tokens: &'a [Token],
    pub tastes: &'a [Taste],
    pub rules: &'a [String],
    pub guides: &'a [(String, String)],
    pub components: &'a [crate::components::Component],
    pub screens: &'a [(String, f64)],
}

/// The project's design language for coding agents outside Beryl (after ibelick's
/// `create-design-md`): tokens, taste rules, approved rules and component conventions.
pub fn design_md(i: &DesignMdInput) -> String {
    let mut s = format!(
        "# DESIGN.md · {}\n\nThe design language of {}, written by Beryl. Build UI with these values and rules; they win over defaults. Regenerate it from Beryl rather than editing by hand.\n",
        i.project, i.project
    );
    let active: Vec<&Taste> = i.tastes.iter().filter(|t| t.active).collect();
    if let Some(t) = active.first() {
        s.push_str(&format!("\n## Taste: {}\n\n", t.name));
        if !t.feels.is_empty() {
            s.push_str(&format!("**Feels:** {}\n\n", t.feels));
        }
        s.push_str("**Rules**\n\n");
        for r in &t.rules {
            s.push_str(&format!("- {r}\n"));
        }
        if !t.avoid.is_empty() {
            s.push_str(&format!("\n**Avoid:** {}\n", t.avoid));
        }
        if !t.swaps.is_empty() && t.swaps != ["none"] {
            s.push_str(&format!("\n**Font swaps:** {}\n", t.swaps.join("; ")));
        }
    }
    if !i.rules.is_empty() || !i.guides.is_empty() {
        s.push_str("\n## Rules\n\n");
        for r in i.rules {
            s.push_str(&format!("- {r}\n"));
        }
        for (name, text) in i.guides {
            s.push_str(&format!("\n### {name}\n\n{}\n", text.trim()));
        }
    }
    let plain: Vec<&Token> = i.tokens.iter().filter(|t| t.kind != TokenKind::Typography).collect();
    if !plain.is_empty() {
        let modes: std::collections::BTreeSet<&String> = plain.iter().flat_map(|t| t.modes.keys()).collect();
        let heads: String = modes.iter().map(|m| format!(" {m} |")).collect();
        let lines: String = modes.iter().map(|_| " --- |").collect();
        s.push_str(&format!("\n## Tokens\n\nCSS custom properties; use `var(--name)`, never the raw value.\n\n| Token | Light | Dark |{heads} Group |\n| --- | --- | --- |{lines} --- |\n"));
        for t in plain {
            let own: String = modes.iter().map(|m| format!(" {} |", t.modes.get(*m).map(|d| format!("`{}`", d.replace('|', "\\|"))).unwrap_or_else(|| "as light".into()))).collect();
            s.push_str(&format!("| `--{}` | `{}` | {} |{own} {} |\n", t.name, t.light.replace('|', "\\|"), t.dark.as_deref().map(|d| format!("`{}`", d.replace('|', "\\|"))).unwrap_or_else(|| "same".into()), t.group.as_deref().unwrap_or("")));
        }
    }
    let styles: Vec<&Token> = i.tokens.iter().filter(|t| t.kind == TokenKind::Typography).collect();
    if !styles.is_empty() {
        s.push_str("\n## Text styles\n\n");
        for t in styles {
            if let Some(ty) = &t.typography {
                s.push_str(&format!("- `{}`: {} {} {}px/{}, tracking {}\n", t.name, ty.family, ty.weight, ty.size, ty.line_height, ty.tracking));
            }
        }
    }
    if !i.screens.is_empty() {
        s.push_str("\n## Screens\n\n");
        for (name, w) in i.screens {
            s.push_str(&format!("- {name}: {w}px\n"));
        }
    }
    if !i.components.is_empty() {
        s.push_str("\n## Components\n\nReuse these before building new ones. Properties are the only things that vary; states are styles, not separate components.\n\n");
        for c in i.components {
            s.push_str(&format!("### {}\n\n", c.name));
            if let Some(d) = c.description.as_deref().filter(|d| !d.is_empty()) {
                s.push_str(&format!("{d}\n\n"));
            }
            for p in &c.props {
                let opts = if p.options.is_empty() { String::new() } else { format!(": {}", p.options.join(" | ")) };
                s.push_str(&format!("- prop `{}` ({:?}{opts}), default `{}`\n", p.name, p.kind, p.default));
            }
            if !c.states.is_empty() {
                s.push_str(&format!("- states: {}\n", c.states.iter().map(|st| st.state.clone()).collect::<Vec<_>>().join(", ")));
            }
            if let Some(b) = c.behaviour {
                s.push_str(&format!("- behaves as a {} (role `{}`)\n", b.as_str(), crate::components::Behaviour::role(b.as_str()).unwrap_or("none")));
            }
            if let Some(code) = &c.code {
                s.push_str(&format!("- code: `{}` from `{}`\n", code.export, code.path));
            }
            s.push('\n');
        }
    }
    s
}

// ---------- adherence ----------

/** One way a frame breaks a taste. */
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// `colour`, `font`, `radius`, `weight`, `shadow`, `accent`.
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Adherence {
    /// Checks that passed, of `checks`.
    pub passed: u32,
    pub checks: u32,
    pub findings: Vec<Finding>,
}

fn first_family(stack: &str) -> String {
    stack.split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']).to_lowercase()
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Checks what a frame renders (its digest) against a taste: colours from its values and
/// palette (or mixes of two of them), its families, its radii, and its Avoid line's numbers.
pub fn adherence(t: &Taste, d: &Digest) -> Adherence {
    let mut out = Adherence::default();
    let check = |ok: bool, kind: &str, message: String, out: &mut Adherence| {
        out.checks += 1;
        if ok {
            out.passed += 1;
        } else {
            out.findings.push(Finding { kind: kind.into(), message });
        }
    };
    // Colours: each ink and fill is a taste colour, or lies between two of them (a tint).
    let mut known: Vec<[f64; 3]> = t.values.iter().filter_map(|v| rgb(&v.value).filter(|_| v.value.starts_with('#'))).collect();
    known.extend(t.palette.iter().filter_map(|s| rgb(&s.hex)));
    known.push([255.0, 255.0, 255.0]);
    let on_palette = |c: [f64; 3]| {
        known.iter().any(|k| dist(*k, c) < 30.0)
            || known.iter().enumerate().any(|(i, a)| {
                known.iter().skip(i + 1).any(|b| {
                    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
                    if len2 < 1.0 {
                        return false;
                    }
                    let tt = (((c[0] - a[0]) * ab[0] + (c[1] - a[1]) * ab[1] + (c[2] - a[2]) * ab[2]) / len2).clamp(0.0, 1.0);
                    dist(c, [a[0] + ab[0] * tt, a[1] + ab[1] * tt, a[2] + ab[2] * tt]) < 18.0
                })
            })
    };
    let total_fill: f64 = d.fill.iter().map(|f| f.weight).sum::<f64>().max(1.0);
    let mut off: Vec<String> = Vec::new();
    for tl in d.ink.iter().chain(d.fill.iter().filter(|f| f.weight / total_fill > 0.01)) {
        if tl.value.contains('@') {
            continue;
        }
        if let Some(c) = rgb(&tl.value)
            && !on_palette(c)
            && !off.contains(&tl.value)
        {
            off.push(tl.value.clone());
        }
    }
    check(off.is_empty(), "colour", format!("colours outside the taste: {}", off.join(", ")), &mut out);
    // Fonts: only the taste's families.
    let families: Vec<String> = ["sans", "display", "mono"].iter().filter_map(|r| t.value(r)).map(first_family).collect();
    if !families.is_empty() {
        let mut stray: Vec<String> = d.types.iter().map(|u| u.family.to_lowercase()).filter(|f| !families.contains(f)).collect();
        stray.sort();
        stray.dedup();
        check(stray.is_empty(), "font", format!("families outside the taste ({}): {}", families.join(", "), stray.join(", ")), &mut out);
    }
    // Radii: the taste's, or none, or fully round.
    if let Some(r) = t.value("radius") {
        let allowed: Vec<f64> = std::iter::once(r.to_owned()).chain(t.radii.iter().cloned()).filter_map(|v| v.split_whitespace().next()?.trim_end_matches("px").parse().ok()).collect();
        let stray: Vec<String> = d
            .radius
            .iter()
            .filter(|x| {
                let v = x.value.split_whitespace().next().unwrap_or("0");
                if v.ends_with('%') {
                    return false;
                }
                let n: f64 = v.trim_end_matches("px").parse().unwrap_or(0.0);
                n > 0.0 && n < 999.0 && !allowed.iter().any(|a| (a - n).abs() <= 1.0 || (n >= 2.0 * a.max(1.0) && n >= 12.0 && x.sample.as_deref() == Some("pill")))
            })
            .map(|x| x.value.clone())
            .collect();
        check(stray.is_empty(), "radius", format!("radii other than {r}: {}", stray.join(", ")), &mut out);
    }
    // Avoid: weights above N, drop shadows.
    let avoid = t.avoid.to_lowercase();
    if let Some(n) = avoid.split("weights above ").nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse::<u16>().ok()) {
        let heavy: Vec<u16> = d.types.iter().map(|u| u.weight).filter(|w| *w > n).collect();
        check(heavy.is_empty(), "weight", format!("weights above {n}: {heavy:?}"), &mut out);
    }
    if avoid.contains("drop shadows") {
        let drop: Vec<&Tally> = d.shadow.iter().filter(|s| !s.value.contains("inset")).collect();
        check(drop.is_empty(), "shadow", format!("{} drop shadows; the taste avoids them", drop.len()), &mut out);
    }
    // One accent, sparingly: at most 15% of the filled area.
    if let Some(a) = t.value("accent").and_then(rgb) {
        let share: f64 = d.fill.iter().filter(|f| rgb(&f.value).is_some_and(|c| dist(c, a) < 30.0)).map(|f| f.weight).sum::<f64>() / total_fill * 100.0;
        check(share <= 15.0, "accent", format!("the accent fills {}% of the area (at most 15%)", share.round()), &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Vec<u8> {
        // 100×100: 70% cream ground, 20% navy, 10% orange.
        let mut px = Vec::new();
        for y in 0..100 {
            for _ in 0..100 {
                let c: [u8; 3] = if y < 70 { [0xf4, 0xef, 0xe6] } else if y < 90 { [0x1b, 0x26, 0x3b] } else { [0xf2, 0x6b, 0x1d] };
                px.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        px
    }

    #[test]
    fn a_palette_has_shares_and_is_stable() {
        let p = palette(&picture(), 100, 100);
        assert_eq!(p.colours.len(), 3, "{p:?}");
        assert_eq!(p.colours[0].hex, "#f4efe6");
        assert!((p.colours[0].share - 70.0).abs() < 0.6);
        assert_eq!(p.colours[2].hex, "#f26b1d");
        assert_eq!(p, palette(&picture(), 100, 100));
    }

    #[test]
    fn a_picture_drafts_values_and_rules() {
        let p = palette(&picture(), 100, 100);
        let t = validate(from_palette("Poster", TasteSource { kind: SourceKind::Image, label: "poster.png".into() }, &p)).unwrap();
        assert_eq!(t.value("ground"), Some("#f4efe6"));
        assert_eq!(t.value("ink"), Some("#1b263b"));
        assert_eq!(t.value("accent"), Some("#f26b1d"));
        assert!(t.rules.iter().all(|r| r.chars().any(|c| c.is_ascii_digit())));
        let pieces = board(&t);
        let names: Vec<&str> = pieces.iter().map(|p| p.name.split(" · ").next().unwrap()).collect();
        assert_eq!(names.first(), Some(&"Palette"));
        assert!(names.contains(&"Signature") && names.contains(&"Application"));
        assert!(pieces.iter().all(|p| !p.html.contains("<img") && !p.html.contains("<script")));
    }

    #[test]
    fn boards_keep_the_compare_order_and_every_state() {
        let p = palette(&picture(), 100, 100);
        let t = validate(from_palette("Poster", TasteSource { kind: SourceKind::Image, label: "poster.png".into() }, &p)).unwrap();
        assert_eq!(t.notes.first().map(String::as_str), Some(COMPARE));
        let site = validate(from_palette("Site", TasteSource { kind: SourceKind::Url, label: "https://example.com".into() }, &p)).unwrap();
        let button = board(&site).into_iter().find(|p| p.name.starts_with("Button")).expect("a button piece");
        for state in ["Rest", "Hover", "Press", "Focus", "Disabled"] {
            assert!(button.html.contains(&format!(">{state}</p>")), "{state} missing");
        }
    }

    #[test]
    fn the_accent_is_never_the_ink() {
        // A meadow: pale ground, a green that reads as ink, a small yellow.
        let mut px = Vec::new();
        for y in 0..80 {
            for _ in 0..100 {
                let c: [u8; 3] = if y < 50 { [0xf3, 0xf7, 0xee] } else if y < 74 { [0x2f, 0x5d, 0x3a] } else { [0xe0, 0xb3, 0x3c] };
                px.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        let t = validate(from_palette("Meadow", TasteSource::default(), &palette(&px, 100, 80))).unwrap();
        assert_eq!(t.value("ink"), Some("#2f5d3a"));
        assert_eq!(t.value("accent"), Some("#e0b33c"));
        assert!(t.rules.iter().any(|r| r.starts_with("Only 3 colours")), "{:?}", t.rules);
    }

    #[test]
    fn fonts_swap_to_open_faces() {
        assert_eq!(open_face("Söhne"), Some("Inter".into()));
        assert_eq!(open_face("Circular Std"), Some("Manrope".into()));
        assert_eq!(open_face("Inter"), None);
        assert_eq!(open_face("Acme Mono"), Some("JetBrains Mono".into()));
        assert_eq!(open_face("Inter Variable"), None);
        assert_eq!(ease_of("opacity 0.15s cubic-bezier(0.25, 0.46, 0.45, 0.94)"), "150ms cubic-bezier(0.25, 0.46, 0.45, 0.94)");
        assert_eq!(ease_of("color 120ms ease-out"), "120ms ease-out");
        assert_eq!(stack("system-ui"), "system-ui, sans-serif");
    }

    #[test]
    fn rules_are_checked() {
        let mut t = from_palette("X", TasteSource::default(), &palette(&picture(), 100, 100));
        t.rules.push("Be bold".into());
        assert!(validate(t.clone()).unwrap_err().contains("number"));
        t.rules = vec!["a 1".into(), "b 2".into()];
        assert!(validate(t).unwrap_err().contains("3 to 6"));
        assert_eq!(slug("Linear — dark"), "linear-dark");
        assert_eq!(slug("37 Signals"), "t37-signals");
    }
}
