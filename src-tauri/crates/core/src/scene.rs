// SPDX-License-Identifier: AGPL-3.0-only
//! The scene of a rendered frame (step 13, D-173): boxes, text lines, images and SVG in frame
//! coordinates, as the render window's walker (`src/export/scene.js`) reads them from what the
//! browser drew. Vector exports are built from it: SVG here, PPTX in `pptx`, Figma's format in
//! `figma`. Regions a vector format cannot hold arrive as `Raster` nodes, filled with a PNG crop
//! of the frame before writing.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    pub scene: Option<Node>,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Node {
    Box(Box<BoxNode>),
    Text(TextRun),
    Img(ImgNode),
    Svg(SvgNode),
    Raster(RasterNode),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BoxNode {
    #[serde(flatten)]
    pub r: Rect,
    pub id: Option<String>,
    pub name: Option<String>,
    #[serde(default)]
    pub tag: String,
    pub opacity: Option<f64>,
    pub bg: Option<String>,
    #[serde(default)]
    pub fills: Vec<Fill>,
    pub radius: Option<[f64; 4]>,
    pub border: Option<Border>,
    pub outline: Option<Outline>,
    pub shadow: Option<Vec<Shadow>>,
    #[serde(default)]
    pub clip: bool,
    pub layout: Option<Layout>,
    pub pos: Option<String>,
    #[serde(default)]
    pub kids: Vec<Node>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Fill {
    Linear { angle: f64, stops: Vec<Stop> },
    Radial { shape: String, at: [f64; 2], stops: Vec<Stop> },
    Image { src: String, size: String, pos: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stop {
    pub c: String,
    pub p: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Border {
    pub w: [f64; 4],
    pub c: [String; 4],
    pub style: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outline {
    pub w: f64,
    pub c: String,
    pub off: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    pub c: String,
    pub inset: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layout {
    pub kind: String,
    pub dir: String,
    pub wrap: Option<bool>,
    pub gap: f64,
    #[serde(rename = "colGap")]
    pub col_gap: f64,
    pub pad: [f64; 4],
    pub justify: String,
    pub align: String,
    pub cols: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub base: f64,
    pub family: String,
    pub size: f64,
    pub weight: f64,
    #[serde(default)]
    pub italic: bool,
    pub color: String,
    pub ls: Option<f64>,
    pub deco: Option<String>,
    /// Lines of one paragraph (one text node) share this number.
    #[serde(default)]
    pub para: Option<u32>,
    /// The paragraph's alignment: left, center, right or justify.
    #[serde(default)]
    pub align: Option<String>,
    /// The distance between its lines' tops, else its declared line height.
    #[serde(default)]
    pub lh: Option<f64>,
    /// Where its lines wrap: the element's content box (x, w), when the text is all it holds.
    #[serde(default)]
    #[serde(rename = "box")]
    pub box_: Option<ParaBox>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ParaBox {
    pub x: f64,
    pub w: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImgNode {
    #[serde(flatten)]
    pub r: Rect,
    pub id: Option<String>,
    pub name: Option<String>,
    pub opacity: Option<f64>,
    pub src: Option<String>,
    pub fit: Option<String>,
    pub radius: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SvgNode {
    #[serde(flatten)]
    pub r: Rect,
    pub id: Option<String>,
    pub name: Option<String>,
    pub opacity: Option<f64>,
    pub color: Option<String>,
    pub markup: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RasterNode {
    #[serde(flatten)]
    pub r: Rect,
    pub id: Option<String>,
    pub name: Option<String>,
    pub opacity: Option<f64>,
    pub why: String,
    /// A PNG data URL of the region, filled in before writing.
    pub src: Option<String>,
}

impl Node {
    pub fn rect(&self) -> Rect {
        match self {
            Node::Box(b) => b.r.clone(),
            Node::Img(i) => i.r.clone(),
            Node::Svg(s) => s.r.clone(),
            Node::Raster(r) => r.r.clone(),
            Node::Text(t) => Rect { x: t.x, y: t.y, w: t.w, h: t.h },
        }
    }

    /// Every node, depth first.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Node)) {
        f(self);
        if let Node::Box(b) = self {
            for k in &b.kids {
                k.walk(f);
            }
        }
    }

    pub fn walk_mut(&mut self, f: &mut impl FnMut(&mut Node)) {
        f(self);
        if let Node::Box(b) = self {
            for k in &mut b.kids {
                k.walk_mut(f);
            }
        }
    }
}

impl Scene {
    /// The regions to crop from a PNG of the frame: (index in walk order, rect).
    pub fn raster_regions(&self) -> Vec<Rect> {
        let mut out = Vec::new();
        if let Some(s) = &self.scene {
            s.walk(&mut |n| {
                if let Node::Raster(r) = n {
                    out.push(r.r.clone());
                }
            });
        }
        out
    }

    /// Fills the raster nodes, in walk order, with `srcs`.
    pub fn fill_rasters(&mut self, srcs: Vec<Option<String>>) {
        let mut it = srcs.into_iter();
        if let Some(s) = &mut self.scene {
            s.walk_mut(&mut |n| {
                if let Node::Raster(r) = n {
                    r.src = it.next().flatten();
                }
            });
        }
    }

    /// How the layers came across: vector nodes, rasterized ones and why.
    pub fn report(&self) -> SceneReport {
        let mut rep = SceneReport::default();
        if let Some(s) = &self.scene {
            s.walk(&mut |n| match n {
                Node::Raster(r) => rep.rasterized.push(RasterLine { id: r.id.clone(), name: r.name.clone(), why: r.why.clone() }),
                Node::Text(_) => {}
                _ => rep.vector += 1,
            });
        }
        rep.truncated = self.truncated;
        rep
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct SceneReport {
    pub vector: u32,
    pub rasterized: Vec<RasterLine>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RasterLine {
    pub id: Option<String>,
    pub name: Option<String>,
    pub why: String,
}

// ---------- colours ----------

/// A CSS colour as the browser computes it (`rgb()`, `rgba()`, `color(srgb …)`, `oklch()`,
/// `oklab()`, `#hex`, a few names) as straight sRGB 0–1 with alpha.
pub fn parse_color(s: &str) -> Option<[f64; 4]> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        let v: Vec<f64> = match h.len() {
            3 | 4 => h.chars().map(|c| c.to_digit(16).map(|d| f64::from(d * 17) / 255.0)).collect::<Option<_>>()?,
            6 | 8 => (0..h.len() / 2).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok().map(|d| f64::from(d) / 255.0)).collect::<Option<_>>()?,
            _ => return None,
        };
        return Some([v[0], v[1], v[2], v.get(3).copied().unwrap_or(1.0)]);
    }
    match s.as_str() {
        "transparent" => return Some([0.0, 0.0, 0.0, 0.0]),
        "black" => return Some([0.0, 0.0, 0.0, 1.0]),
        "white" => return Some([1.0, 1.0, 1.0, 1.0]),
        _ => {}
    }
    let open = s.find('(')?;
    let func = &s[..open];
    let inner = s[open + 1..].trim_end_matches(')');
    let (main, alpha) = match inner.split_once('/') {
        Some((m, a)) => (m, Some(a.trim())),
        None => (inner, None),
    };
    let parts: Vec<&str> = main.split(|c: char| c == ',' || c.is_whitespace()).filter(|p| !p.is_empty()).collect();
    let val = |p: &str, scale: f64| -> f64 {
        if let Some(v) = p.strip_suffix('%') { v.parse::<f64>().unwrap_or(0.0) / 100.0 * scale } else if p == "none" { 0.0 } else { p.parse().unwrap_or(0.0) }
    };
    let a = |p: Option<&str>| p.map(|p| if let Some(v) = p.strip_suffix('%') { v.parse::<f64>().unwrap_or(100.0) / 100.0 } else { p.parse().unwrap_or(1.0) }).unwrap_or(1.0);
    match func {
        "rgb" | "rgba" => {
            if parts.len() < 3 {
                return None;
            }
            let alpha = a(alpha.or(parts.get(3).copied()));
            Some([val(parts[0], 255.0) / 255.0, val(parts[1], 255.0) / 255.0, val(parts[2], 255.0) / 255.0, alpha])
        }
        "color" => {
            let space = *parts.first()?;
            let c = [val(parts.get(1)?, 1.0), val(parts.get(2)?, 1.0), val(parts.get(3)?, 1.0)];
            let rgb = match space {
                "srgb" => c,
                "display-p3" | "srgb-linear" => c,
                _ => return None,
            };
            Some([rgb[0], rgb[1], rgb[2], a(alpha)])
        }
        "oklch" => {
            if parts.len() < 3 {
                return None;
            }
            let l = val(parts[0], 1.0);
            let c = val(parts[1], 0.4);
            let h = parts[2].trim_end_matches("deg").parse::<f64>().unwrap_or(0.0).to_radians();
            let [r, g, b] = oklab_to_srgb(l, c * h.cos(), c * h.sin());
            Some([r, g, b, a(alpha)])
        }
        "oklab" => {
            if parts.len() < 3 {
                return None;
            }
            let [r, g, b] = oklab_to_srgb(val(parts[0], 1.0), val(parts[1], 0.4), val(parts[2], 0.4));
            Some([r, g, b, a(alpha)])
        }
        _ => None,
    }
}

fn oklab_to_srgb(l: f64, a: f64, b: f64) -> [f64; 3] {
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    let lin = [
        4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_,
        -1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701 * s_,
    ];
    lin.map(|v| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    })
}

/// `#rrggbb` and the alpha, for formats that keep opacity apart.
pub fn hex_alpha(s: &str) -> Option<(String, f64)> {
    let [r, g, b, a] = parse_color(s)?;
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some((format!("#{:02x}{:02x}{:02x}", c(r), c(g), c(b)), a))
}

// ---------- SVG ----------

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn n(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r == r.trunc() { format!("{}", r as i64) } else { format!("{r}") }
}

/// `fill="#…" fill-opacity="…"` for a CSS colour, or none for clear.
fn paint(attr: &str, c: &str) -> Option<String> {
    let (hex, a) = hex_alpha(c)?;
    if a <= 0.0 {
        return None;
    }
    Some(if a < 1.0 { format!(" {attr}=\"{hex}\" {attr}-opacity=\"{}\"", n(a)) } else { format!(" {attr}=\"{hex}\"") })
}

/// A rounded rectangle's outline; the four radii scaled down as CSS does when they overlap.
fn round_rect(r: &Rect, rad: [f64; 4], inset: f64) -> String {
    let (x, y, w, h) = (r.x + inset, r.y + inset, (r.w - 2.0 * inset).max(0.0), (r.h - 2.0 * inset).max(0.0));
    let mut k = rad.map(|v| (v - inset).max(0.0));
    let f = [w / (k[0] + k[1]).max(1e-9), h / (k[1] + k[2]).max(1e-9), w / (k[2] + k[3]).max(1e-9), h / (k[3] + k[0]).max(1e-9)].into_iter().fold(1.0_f64, f64::min);
    if f < 1.0 {
        k = k.map(|v| v * f);
    }
    let [tl, tr, br, bl] = k;
    format!(
        "M{} {}H{}A{} {} 0 0 1 {} {}V{}A{} {} 0 0 1 {} {}H{}A{} {} 0 0 1 {} {}V{}A{} {} 0 0 1 {} {}Z",
        n(x + tl), n(y), n(x + w - tr), n(tr), n(tr), n(x + w), n(y + tr), n(y + h - br), n(br), n(br), n(x + w - br), n(y + h), n(x + bl), n(bl), n(bl), n(x), n(y + h - bl), n(y + tl), n(tl), n(tl), n(x + tl), n(y)
    )
}

fn shape(r: &Rect, rad: Option<[f64; 4]>, inset: f64) -> String {
    match rad {
        Some(k) if k.iter().any(|v| *v > inset) && k.iter().any(|v| (v - k[0]).abs() > 0.01) => format!("<path d=\"{}\"", round_rect(r, k, inset)),
        Some(k) if k[0] > inset => {
            let w = (r.w - 2.0 * inset).max(0.0);
            let h = (r.h - 2.0 * inset).max(0.0);
            let rr = (k[0] - inset).min(w / 2.0).min(h / 2.0);
            format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\"", n(r.x + inset), n(r.y + inset), n(w), n(h), n(rr))
        }
        _ => format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"", n(r.x + inset), n(r.y + inset), n((r.w - 2.0 * inset).max(0.0)), n((r.h - 2.0 * inset).max(0.0))),
    }
}

struct Svg {
    defs: String,
    next: usize,
}

impl Svg {
    fn id(&mut self, p: &str) -> String {
        self.next += 1;
        format!("{p}{}", self.next)
    }

    fn gradient(&mut self, f: &Fill, r: &Rect) -> Option<String> {
        let id = self.id("g");
        let stop_tags = |stops: &[Stop]| -> String {
            stops
                .iter()
                .filter_map(|s| {
                    let (hex, a) = hex_alpha(&s.c)?;
                    Some(format!("<stop offset=\"{}\" stop-color=\"{hex}\"{}/>", n(s.p.clamp(0.0, 1.0)), if a < 1.0 { format!(" stop-opacity=\"{}\"", n(a)) } else { String::new() }))
                })
                .collect()
        };
        match f {
            Fill::Linear { angle, stops } => {
                // CSS: the gradient line passes through the centre at `angle` (0 = up), long
                // enough that the corners get the end colours.
                let t = angle.to_radians();
                let (sx, sy) = (t.sin(), -t.cos());
                let half = (r.w * sx.abs() + r.h * sy.abs()) / 2.0;
                let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                self.defs.push_str(&format!(
                    "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{}</linearGradient>",
                    n(cx - sx * half),
                    n(cy - sy * half),
                    n(cx + sx * half),
                    n(cy + sy * half),
                    stop_tags(stops)
                ));
            }
            Fill::Radial { shape, at, stops } => {
                let (cx, cy) = (r.x + r.w * at[0], r.y + r.h * at[1]);
                // farthest-corner, as CSS defaults.
                let dx = (at[0]).max(1.0 - at[0]) * r.w;
                let dy = (at[1]).max(1.0 - at[1]) * r.h;
                let (rx, ry) = if shape == "circle" {
                    let d = dx.hypot(dy);
                    (d, d)
                } else {
                    (dx * std::f64::consts::SQRT_2, dy * std::f64::consts::SQRT_2)
                };
                self.defs.push_str(&format!(
                    "<radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"0\" cy=\"0\" r=\"1\" gradientTransform=\"translate({} {}) scale({} {})\">{}</radialGradient>",
                    n(cx),
                    n(cy),
                    n(rx.max(0.01)),
                    n(ry.max(0.01)),
                    stop_tags(stops)
                ));
            }
            Fill::Image { .. } => return None,
        }
        Some(id)
    }

    fn node(&mut self, node: &Node, out: &mut String) {
        match node {
            Node::Text(t) => text(t, out),
            Node::Img(i) => {
                let Some(src) = &i.src else { return };
                let clip = i.radius.filter(|k| k.iter().any(|v| *v > 0.0)).map(|k| self.clip(&i.r, Some(k)));
                let ar = match i.fit.as_deref() {
                    Some("cover") => "xMidYMid slice",
                    Some("contain") | Some("scale-down") => "xMidYMid meet",
                    _ => "none",
                };
                out.push_str(&format!(
                    "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{ar}\" href=\"{}\"{}{}/>",
                    n(i.r.x),
                    n(i.r.y),
                    n(i.r.w),
                    n(i.r.h),
                    esc(src),
                    clip.map(|c| format!(" clip-path=\"url(#{c})\"")).unwrap_or_default(),
                    opacity(i.opacity)
                ));
            }
            Node::Svg(s) => {
                // Nested <svg> keeps its own viewBox; `color` feeds currentColor.
                let inner = s.markup.trim();
                let inner = inner.strip_prefix("<svg").unwrap_or(inner);
                out.push_str(&format!(
                    "<svg x=\"{}\" y=\"{}\"{}{}{inner}",
                    n(s.r.x),
                    n(s.r.y),
                    s.color.as_deref().and_then(hex_alpha).map(|(h, _)| format!(" color=\"{h}\"")).unwrap_or_default(),
                    opacity(s.opacity)
                ));
            }
            Node::Raster(r) => {
                if let Some(src) = &r.src {
                    out.push_str(&format!(
                        "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" href=\"{}\"/>",
                        n(r.r.x),
                        n(r.r.y),
                        n(r.r.w),
                        n(r.r.h),
                        esc(src)
                    ));
                }
            }
            Node::Box(b) => self.boxed(b, out),
        }
    }

    fn clip(&mut self, r: &Rect, rad: Option<[f64; 4]>) -> String {
        let id = self.id("c");
        self.defs.push_str(&format!("<clipPath id=\"{id}\">{}/></clipPath>", shape(r, rad, 0.0)));
        id
    }

    fn boxed(&mut self, b: &BoxNode, out: &mut String) {
        let label = b.name.as_deref().map(|nm| format!(" data-name=\"{}\"", esc(nm))).unwrap_or_default();
        let id = b.id.as_deref().map(|i| format!(" id=\"{}\"", esc(i))).unwrap_or_default();
        out.push_str(&format!("<g{id}{label}{}>", opacity(b.opacity)));
        // Outer shadows, under the box.
        for s in b.shadow.iter().flatten().filter(|s| !s.inset.unwrap_or(false)).rev() {
            let Some(fill) = paint("fill", &s.c) else { continue };
            let f = self.id("s");
            self.defs.push_str(&format!(
                "<filter id=\"{f}\" x=\"-50%\" y=\"-50%\" width=\"200%\" height=\"200%\"><feGaussianBlur stdDeviation=\"{}\"/></filter>",
                n(s.blur / 2.0)
            ));
            let r = Rect { x: b.r.x + s.x - s.spread, y: b.r.y + s.y - s.spread, w: b.r.w + 2.0 * s.spread, h: b.r.h + 2.0 * s.spread };
            let rad = b.radius.map(|k| k.map(|v| if v > 0.0 { v + s.spread } else { v }));
            out.push_str(&format!("{}{fill}{}/>", shape(&r, rad, 0.0), if s.blur > 0.0 { format!(" filter=\"url(#{f})\"") } else { String::new() }));
        }
        if let Some(bg) = b.bg.as_deref().and_then(|c| paint("fill", c)) {
            out.push_str(&format!("{}{bg}/>", shape(&b.r, b.radius, 0.0)));
        }
        for f in &b.fills {
            match f {
                Fill::Image { src, size, pos: _ } => {
                    let clip = self.clip(&b.r, b.radius);
                    let ar = match size.as_str() {
                        "cover" => "xMidYMid slice",
                        "contain" => "xMidYMid meet",
                        _ => "none",
                    };
                    out.push_str(&format!(
                        "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{ar}\" href=\"{}\" clip-path=\"url(#{clip})\"/>",
                        n(b.r.x),
                        n(b.r.y),
                        n(b.r.w),
                        n(b.r.h),
                        esc(src)
                    ));
                }
                g => {
                    if let Some(gid) = self.gradient(g, &b.r) {
                        out.push_str(&format!("{} fill=\"url(#{gid})\"/>", shape(&b.r, b.radius, 0.0)));
                    }
                }
            }
        }
        // Inner shadows: a blurred ring clipped to the box.
        let inner: Vec<&Shadow> = b.shadow.iter().flatten().filter(|s| s.inset.unwrap_or(false)).collect();
        if !inner.is_empty() {
            let clip = self.clip(&b.r, b.radius);
            for s in inner {
                let Some((hex, a)) = hex_alpha(&s.c) else { continue };
                let f = self.id("s");
                self.defs.push_str(&format!(
                    "<filter id=\"{f}\" x=\"-50%\" y=\"-50%\" width=\"200%\" height=\"200%\"><feGaussianBlur stdDeviation=\"{}\"/></filter>",
                    n(s.blur / 2.0)
                ));
                let hole = Rect { x: b.r.x + s.x + s.spread, y: b.r.y + s.y + s.spread, w: (b.r.w - 2.0 * s.spread).max(0.0), h: (b.r.h - 2.0 * s.spread).max(0.0) };
                let big = s.blur + s.spread.abs() + s.x.abs() + s.y.abs() + 4.0;
                out.push_str(&format!(
                    "<path clip-path=\"url(#{clip})\" fill-rule=\"evenodd\" fill=\"{hex}\" fill-opacity=\"{}\"{} d=\"M{} {}h{}v{}h{}Z{}\"/>",
                    n(a),
                    if s.blur > 0.0 { format!(" filter=\"url(#{f})\"") } else { String::new() },
                    n(b.r.x - big),
                    n(b.r.y - big),
                    n(b.r.w + 2.0 * big),
                    n(b.r.h + 2.0 * big),
                    n(-(b.r.w + 2.0 * big)),
                    round_rect(&hole, b.radius.unwrap_or_default(), 0.0)
                ));
            }
        }
        // Children, clipped when the box hides overflow.
        if !b.kids.is_empty() {
            if b.clip {
                let c = self.clip(&b.r, b.radius);
                out.push_str(&format!("<g clip-path=\"url(#{c})\">"));
            }
            for k in &b.kids {
                self.node(k, out);
            }
            if b.clip {
                out.push_str("</g>");
            }
        }
        // Borders over the content, as CSS paints them.
        if let Some(bd) = &b.border {
            let uniform = bd.w.iter().all(|w| (w - bd.w[0]).abs() < 0.01) && bd.c.iter().all(|c| *c == bd.c[0]);
            let dash = match bd.style.as_deref() {
                Some("dashed") => format!(" stroke-dasharray=\"{} {}\"", n(bd.w[0] * 3.0), n(bd.w[0] * 3.0)),
                Some("dotted") => format!(" stroke-dasharray=\"0 {}\" stroke-linecap=\"round\"", n(bd.w[0] * 2.0)),
                _ => String::new(),
            };
            if uniform && bd.w[0] > 0.0 {
                if let Some(stroke) = paint("stroke", &bd.c[0]) {
                    out.push_str(&format!("{} fill=\"none\"{stroke} stroke-width=\"{}\"{dash}/>", shape(&b.r, b.radius, bd.w[0] / 2.0), n(bd.w[0])));
                }
            } else {
                let r = &b.r;
                let sides = [
                    (r.x, r.y + bd.w[0] / 2.0, r.x + r.w, r.y + bd.w[0] / 2.0),
                    (r.x + r.w - bd.w[1] / 2.0, r.y, r.x + r.w - bd.w[1] / 2.0, r.y + r.h),
                    (r.x, r.y + r.h - bd.w[2] / 2.0, r.x + r.w, r.y + r.h - bd.w[2] / 2.0),
                    (r.x + bd.w[3] / 2.0, r.y, r.x + bd.w[3] / 2.0, r.y + r.h),
                ];
                for (i, (x1, y1, x2, y2)) in sides.into_iter().enumerate() {
                    if bd.w[i] <= 0.0 {
                        continue;
                    }
                    if let Some(stroke) = paint("stroke", &bd.c[i]) {
                        out.push_str(&format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{stroke} stroke-width=\"{}\"/>", n(x1), n(y1), n(x2), n(y2), n(bd.w[i])));
                    }
                }
            }
        }
        if let Some(o) = &b.outline
            && let Some(stroke) = paint("stroke", &o.c)
        {
            let grow = o.off + o.w / 2.0;
            let r = Rect { x: b.r.x - grow, y: b.r.y - grow, w: b.r.w + 2.0 * grow, h: b.r.h + 2.0 * grow };
            let rad = b.radius.map(|k| k.map(|v| if v > 0.0 { v + grow } else { v }));
            out.push_str(&format!("{} fill=\"none\"{stroke} stroke-width=\"{}\"/>", shape(&r, rad, 0.0), n(o.w)));
        }
        out.push_str("</g>");
    }
}

fn opacity(o: Option<f64>) -> String {
    o.filter(|v| *v < 1.0).map(|v| format!(" opacity=\"{}\"", n(v))).unwrap_or_default()
}

/// The first family of a CSS font-family list, unquoted.
pub fn first_family(f: &str) -> String {
    f.split(',').next().unwrap_or("").trim().trim_matches(|c| c == '"' || c == '\'').to_owned()
}

fn text(t: &TextRun, out: &mut String) {
    let Some(fill) = paint("fill", &t.color) else { return };
    let deco = t.deco.as_deref().map(|d| format!(" text-decoration=\"{}\"", esc(d))).unwrap_or_default();
    out.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" font-weight=\"{}\"{}{}{fill}{deco} xml:space=\"preserve\">{}</text>",
        n(t.x),
        n(t.base),
        esc(&t.family.replace('"', "'")),
        n(t.size),
        n(t.weight),
        if t.italic { " font-style=\"italic\"" } else { "" },
        t.ls.map(|l| format!(" letter-spacing=\"{}\"", n(l))).unwrap_or_default(),
        esc(&t.text)
    ));
}

/// The scene as an SVG document. `fonts` is CSS (`@font-face` rules) to embed, or empty.
pub fn to_svg(scene: &Scene, fonts: &str) -> String {
    let mut s = Svg { defs: String::new(), next: 0 };
    let mut body = String::new();
    if let Some(root) = &scene.scene {
        s.node(root, &mut body);
    }
    let style = if fonts.is_empty() { String::new() } else { format!("<style>{fonts}</style>") };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><defs>{style}{}</defs>{body}</svg>",
        s.defs,
        w = n(scene.w),
        h = n(scene.h)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse() {
        assert_eq!(hex_alpha("rgb(255, 0, 0)").unwrap(), ("#ff0000".into(), 1.0));
        assert_eq!(hex_alpha("rgba(0, 0, 0, 0.5)").unwrap(), ("#000000".into(), 0.5));
        assert_eq!(hex_alpha("rgb(0 128 255 / 25%)").unwrap(), ("#0080ff".into(), 0.25));
        assert_eq!(hex_alpha("#abc").unwrap().0, "#aabbcc");
        assert_eq!(hex_alpha("color(srgb 1 1 1 / 0.2)").unwrap(), ("#ffffff".into(), 0.2));
        // oklch(62.8% 0.2577 29.23) is sRGB red.
        let (h, _) = hex_alpha("oklch(0.628 0.2577 29.23)").unwrap();
        assert_eq!(h, "#ff0000");
    }

    #[test]
    fn svg_of_a_card() {
        let json = r##"{"w":200,"h":100,"scene":{"t":"box","x":0,"y":0,"w":200,"h":100,"bg":"rgb(255, 255, 255)","radius":[12,12,12,12],
          "shadow":[{"x":0,"y":2,"blur":8,"spread":0,"c":"rgba(0, 0, 0, 0.1)"}],
          "border":{"w":[1,1,1,1],"c":["rgb(225, 228, 232)","rgb(225, 228, 232)","rgb(225, 228, 232)","rgb(225, 228, 232)"],"style":"solid"},
          "fills":[{"kind":"linear","angle":90,"stops":[{"c":"#000","p":0},{"c":"rgba(0,0,0,0)","p":1}]}],
          "kids":[{"t":"text","text":"Hello & <you>","x":16,"y":10,"w":80,"h":20,"base":25,"family":"\"Inter\", sans-serif","size":16,"weight":600,"color":"rgb(17, 19, 21)"},
                  {"t":"raster","x":100,"y":0,"w":50,"h":50,"why":"background blur","src":"data:image/png;base64,AA"}]}}"##;
        let scene: Scene = serde_json::from_str(json).unwrap();
        let svg = to_svg(&scene, "");
        assert!(svg.contains("rx=\"12\""));
        assert!(svg.contains("Hello &amp; &lt;you&gt;"));
        assert!(svg.contains("font-family=\"'Inter', sans-serif\""));
        assert!(svg.contains("<linearGradient"));
        assert!(svg.contains("x1=\"0\" y1=\"50\" x2=\"200\" y2=\"50\""));
        assert!(svg.contains("feGaussianBlur stdDeviation=\"4\""));
        assert!(svg.contains("stroke-width=\"1\""));
        assert!(svg.contains("href=\"data:image/png;base64,AA\""));
        let rep = scene.report();
        assert_eq!(rep.rasterized.len(), 1);
        assert_eq!(rep.rasterized[0].why, "background blur");
        // Well-formed XML.
        assert_eq!(svg.matches("<g").count(), svg.matches("</g>").count());
    }

    #[test]
    fn mixed_radii_use_a_path() {
        let r = Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        assert!(shape(&r, Some([10.0, 0.0, 10.0, 0.0]), 0.0).starts_with("<path"));
        // Radii larger than the box scale down together.
        let p = round_rect(&r, [10.0, 10.0, 10.0, 10.0], 0.0);
        assert!(p.contains("A5 5"));
    }
}
