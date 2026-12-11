// SPDX-License-Identifier: AGPL-3.0-only
//! Materials (step 11, D-165): Frosted, Liquid glass, Tinted, Grain and Shader, stored as a
//! node's `mat` entries and checked here. The editor draws liquid glass with real displacement
//! (an SVG filter per layer, maps made in a Worker); this module gives the CSS every other
//! renderer uses (agents' screenshots, static documents), with glass falling back to frost.

/// Setting names and what each accepts.
const NUMS: &[(&str, f64, f64)] = &[
    ("blur", 0.0, 60.0),
    ("saturate", 0.0, 300.0),
    ("tint-amount", 0.0, 100.0),
    ("thickness", 0.0, 80.0),
    ("bezel", 0.0, 80.0),
    ("refraction", 0.0, 100.0),
    ("rim", 0.0, 100.0),
    ("rim-angle", 0.0, 360.0),
    ("dispersion", 0.0, 100.0),
    ("glow", 0.0, 100.0),
    ("shadow", 0.0, 100.0),
    ("grain", 0.0, 100.0),
    ("speed", 0.0, 100.0),
];

pub const KINDS: &[&str] = &["frosted", "glass", "tinted", "grain", "shader"];
/// The longest custom GLSL a layer keeps.
pub const GLSL_MAX: usize = 16 * 1024;
pub const SHADERS: &[&str] = &["mesh", "aurora", "noise", "grain", "waves", "dither", "halftone", "metal", "warp"];

/// Whether `k` names a material setting.
pub fn known(k: &str) -> bool {
    matches!(k, "kind" | "shader" | "glsl" | "contrast" | "preset" | "tint" | "colors") || NUMS.iter().any(|n| n.0 == k)
}

/// Checks one material setting and returns its stored form.
pub fn check(k: &str, v: &str) -> Result<String, String> {
    let v = v.trim();
    match k {
        "kind" if KINDS.contains(&v) => Ok(v.to_owned()),
        "kind" => Err(format!("material kind is one of {}", KINDS.join(", "))),
        "shader" if SHADERS.contains(&v) || v == "custom" => Ok(v.to_owned()),
        "shader" => Err(format!("shader is one of {}, or custom (with glsl)", SHADERS.join(", "))),
        // Custom GLSL (D-197): its text, compiled by the editor before it is accepted.
        "glsl" if v.len() > GLSL_MAX => Err(format!("glsl is at most {} KB", GLSL_MAX / 1024)),
        "glsl" if !v.contains("main") => Err("glsl needs a void main() writing o, or Shadertoy's mainImage(out vec4, in vec2)".into()),
        "glsl" => Ok(v.to_owned()),
        "contrast" if v == "on" || v == "off" => Ok(v.to_owned()),
        "contrast" => Err("contrast is on or off".into()),
        "preset" if !v.is_empty() && v.len() <= 64 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') => Ok(v.to_owned()),
        "preset" => Err(format!("{v:?} is not a token name")),
        "tint" => crate::css::validate("color", v).map(|(_, v)| v).map_err(|e| e.describe("tint", v)),
        "colors" => {
            let list: Vec<&str> = v.split(',').map(str::trim).filter(|c| !c.is_empty()).collect();
            if list.is_empty() || list.len() > 4 {
                return Err("colors is a list of 1 to 4 colours".into());
            }
            for c in &list {
                crate::css::validate("color", c).map_err(|e| e.describe("colors", c))?;
            }
            Ok(list.join(", "))
        }
        _ => match NUMS.iter().find(|n| n.0 == k) {
            Some((_, lo, hi)) => match v.trim_end_matches(['%', 'p', 'x']).parse::<f64>() {
                Ok(n) if n >= *lo && n <= *hi => Ok(format!("{}", (n * 100.0).round() / 100.0)),
                _ => Err(format!("{k} is a number from {lo} to {hi}")),
            },
            None => Err(format!(
                "{k:?} is not a material setting (kind, preset, blur, saturate, tint, tint-amount, thickness, bezel, refraction, rim, rim-angle, dispersion, glow, shadow, grain, contrast, shader, glsl, colors, speed)"
            )),
        },
    }
}

/// A preset token's value (`kind:glass;blur:2;…`) as entries.
pub fn parse_preset(v: &str) -> Vec<(String, String)> {
    v.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect()
}

/// Built-in presets: the starting points of the inspector and the `materials` guide.
pub const PRESETS: &[(&str, &str)] = &[
    ("clear", "kind:glass;blur:1;saturate:140;tint:#ffffff;tint-amount:4;thickness:28;bezel:22;refraction:70;rim:60;rim-angle:135;dispersion:20;glow:10;shadow:20"),
    ("regular", "kind:glass;blur:6;saturate:160;tint:#ffffff;tint-amount:14;thickness:22;bezel:18;refraction:50;rim:50;rim-angle:135;dispersion:10;glow:15;shadow:25"),
    ("frosted", "kind:frosted;blur:24;saturate:150;tint:#ffffff;tint-amount:30;rim:30;shadow:20"),
    ("tinted", "kind:tinted;blur:16;saturate:160;tint:#3b6cff;tint-amount:35;rim:30;shadow:20"),
    ("dark", "kind:glass;blur:10;saturate:120;tint:#101014;tint-amount:45;thickness:18;bezel:16;refraction:40;rim:25;rim-angle:135;dispersion:8;glow:0;shadow:35"),
    // Solid Glass (deeplethe/solid-glass, MIT): smoked panes that read solid, the material at the edge.
    ("solid", "kind:frosted;blur:26;saturate:180;tint:#f7f8fb;tint-amount:60;rim:45;shadow:28"),
    ("solid-dark", "kind:frosted;blur:26;saturate:100;tint:#303030;tint-amount:46;rim:16;shadow:60"),
];

fn num(m: &[(String, String)], k: &str, d: f64) -> f64 {
    m.iter().find(|(x, _)| x == k).and_then(|(_, v)| v.parse().ok()).unwrap_or(d)
}

pub fn get<'a>(m: &'a [(String, String)], k: &str) -> Option<&'a str> {
    m.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
}

/// Resolves a node's material: a preset (a project Material token, else a built-in) under the
/// node's own settings.
pub fn resolve(mat: &[(String, String)], tokens: &[crate::design::Token]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    if let Some(p) = get(mat, "preset") {
        let v = tokens
            .iter()
            .find(|t| t.name == p && matches!(t.kind, crate::design::TokenKind::Material))
            .map(|t| t.light.clone())
            .or_else(|| PRESETS.iter().find(|x| x.0 == p).map(|x| x.1.to_owned()));
        if let Some(v) = v {
            out = parse_preset(&v);
        }
    }
    for (k, v) in mat {
        out.retain(|(x, _)| x != k);
        out.push((k.clone(), v.clone()));
    }
    out
}

/// The fallback CSS for one node's resolved material (no SVG displacement).
pub fn fallback_css(id: &str, m: &[(String, String)]) -> String {
    let d = decls(m);
    if d.is_empty() {
        return String::new();
    }
    format!("[data-b-id=\"{id}\"]{{{}}}", d.iter().map(|x| format!("{x} !important")).collect::<Vec<_>>().join(";"))
}

/// A material for exported code (step 13): the backdrop blur inside `@supports`, and without it
/// a near-opaque surface in the tint, so text stays legible in every browser. `sel` is the CSS
/// selector of the layer.
pub fn export_css(sel: &str, m: &[(String, String)]) -> String {
    let d = decls(m);
    if d.is_empty() {
        return String::new();
    }
    let (glass, plain): (Vec<String>, Vec<String>) = d.into_iter().partition(|x| x.starts_with("backdrop-filter") || x.starts_with("background-color: color-mix"));
    let mut out = String::new();
    let kind = get(m, "kind").unwrap_or("");
    let tint = get(m, "tint").unwrap_or("#ffffff");
    let mut base = plain;
    if !glass.is_empty() {
        let amount = num(m, "tint-amount", if kind == "tinted" { 35.0 } else { 20.0 });
        base.insert(0, format!("background-color: color-mix(in oklab, {tint} {:.0}%, transparent)", (amount + 60.0).min(94.0)));
        base.insert(0, "background-color: rgb(255 255 255 / 0.88)".into());
    }
    out.push_str(&format!("{sel}{{{}}}", base.join(";")));
    if !glass.is_empty() {
        let mut g: Vec<String> = Vec::new();
        for x in glass {
            if let Some(v) = x.strip_prefix("backdrop-filter: ") {
                g.push(format!("-webkit-backdrop-filter: {v}"));
            }
            g.push(x);
        }
        out.push_str(&format!("@supports ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))){{{sel}{{{}}}}}", g.join(";")));
    }
    out
}

/// A material's declarations, as the canvas draws it without its displacement.
fn decls(m: &[(String, String)]) -> Vec<String> {
    let kind = get(m, "kind").unwrap_or("");
    if kind.is_empty() {
        return Vec::new();
    }
    let mut d: Vec<String> = Vec::new();
    let tint = get(m, "tint").unwrap_or("#ffffff");
    let amount = num(m, "tint-amount", if kind == "tinted" { 35.0 } else { 20.0 });
    match kind {
        "frosted" | "glass" | "tinted" => {
            let blur = num(m, "blur", if kind == "glass" { 6.0 } else { 20.0 });
            // Glass without its displacement reads as a light frost.
            let blur = if kind == "glass" { blur.max(8.0) } else { blur };
            d.push(format!("backdrop-filter: blur({blur}px) saturate({}%)", num(m, "saturate", 150.0)));
            d.push(format!("background-color: color-mix(in oklab, {tint} {amount}%, transparent)"));
        }
        "shader" => {
            let colors: Vec<&str> = get(m, "colors").unwrap_or("#7c5cff, #00c2ff, #ff7ab6").split(',').map(str::trim).collect();
            d.push(format!("background-image: linear-gradient(135deg, {})", colors.join(", ")));
        }
        _ => {}
    }
    let mut shadows = Vec::new();
    let rim = num(m, "rim", 0.0) / 100.0;
    if rim > 0.0 && kind != "grain" && kind != "shader" {
        let a = num(m, "rim-angle", 135.0).to_radians();
        shadows.push(format!("inset {:.1}px {:.1}px 0 rgb(255 255 255 / {:.2})", -a.cos(), a.sin(), rim * 0.9));
        shadows.push(format!("inset 0 0 0 1px rgb(255 255 255 / {:.2})", rim * 0.35));
    }
    let glow = num(m, "glow", 0.0) / 100.0;
    if glow > 0.0 {
        shadows.push(format!("inset 0 0 24px rgb(255 255 255 / {:.2})", glow * 0.5));
    }
    let shadow = num(m, "shadow", 0.0) / 100.0;
    if shadow > 0.0 {
        shadows.push(format!("0 {:.0}px {:.0}px rgb(0 0 0 / {:.2})", 4.0 + 12.0 * shadow, 12.0 + 36.0 * shadow, 0.08 + 0.22 * shadow));
    }
    if !shadows.is_empty() {
        d.push(format!("box-shadow: {}", shadows.join(", ")));
    }
    if kind == "grain" || num(m, "grain", 0.0) > 0.0 {
        let g = num(m, "grain", 30.0) / 100.0;
        d.push(format!("background-image: {}", grain_url(g)));
        d.push("background-blend-mode: overlay".into());
    }
    d
}

/// Film grain as an SVG noise tile.
pub fn grain_url(amount: f64) -> String {
    format!(
        "url(\"data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='160' height='160'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.85' numOctaves='3' stitchTiles='stitch'/><feColorMatrix values='0 0 0 0 .5 0 0 0 0 .5 0 0 0 0 .5 0 0 0 {:.2} 0'/></filter><rect width='160' height='160' filter='url(%23n)'/></svg>\")",
        amount.clamp(0.0, 1.0) * 0.9
    )
}

/// The fallback CSS for every material in a set of nodes.
pub fn css<'a>(nodes: impl Iterator<Item = (&'a str, &'a [(String, String)])>, tokens: &[crate::design::Token]) -> String {
    nodes.filter(|(_, m)| !m.is_empty()).map(|(id, m)| fallback_css(id, &resolve(m, tokens))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_checked() {
        assert_eq!(check("kind", "glass").unwrap(), "glass");
        assert!(check("kind", "metal").is_err());
        assert_eq!(check("blur", "12px").unwrap(), "12");
        assert!(check("blur", "500").is_err());
        assert!(check("tint", "notacolour").is_err());
        assert_eq!(check("colors", "#fff, red").unwrap(), "#fff, red");
        assert!(check("colors", "#fff, url(x)").is_err());
        assert!(check("refractoin", "1").is_err());
        for preset in ["grain", "waves", "dither", "halftone", "metal", "warp"] {
            assert_eq!(check("shader", preset).unwrap(), preset);
        }
        assert!(check("shader", "plasma").unwrap_err().contains("warp"));
        assert_eq!(check("shader", "custom").unwrap(), "custom");
        assert!(check("glsl", "void main(){ o = vec4(1.0); }").is_ok());
        assert!(check("glsl", "float x = 1.0;").is_err());
        assert!(check("glsl", &format!("void main(){{}}//{}", "x".repeat(GLSL_MAX))).is_err());
    }

    #[test]
    fn presets_resolve_under_node_settings() {
        let m = vec![("preset".to_owned(), "frosted".to_owned()), ("blur".to_owned(), "40".to_owned())];
        let r = resolve(&m, &[]);
        assert_eq!(get(&r, "kind"), Some("frosted"));
        assert_eq!(get(&r, "blur"), Some("40"));
        let css = fallback_css("n1", &r);
        assert!(css.contains("backdrop-filter: blur(40px) saturate(150%) !important"), "{css}");
        assert!(css.starts_with("[data-b-id=\"n1\"]{"));
        let ex = export_css(".nav", &r);
        assert!(ex.starts_with(".nav{background-color: rgb(255 255 255 / 0.88)"), "{ex}");
        assert!(ex.contains("@supports ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))){.nav{-webkit-backdrop-filter: blur(40px) saturate(150%);backdrop-filter"), "{ex}");
        // Every built-in preset is valid setting by setting.
        for (_, v) in PRESETS {
            for (k, v) in parse_preset(v) {
                check(&k, &v).unwrap();
            }
        }
    }
}
