// SPDX-License-Identifier: AGPL-3.0-only
//! Export (step 13, D-173): frames to pictures (PNG, JPG, WebP, AVIF at any scale), vector SVG,
//! vector PDF (one frame or many, each page its frame's size), and code (a standalone HTML page
//! with the glass fallback, JSX, JSX + Tailwind). Shared by the Export dialog and the MCP
//! `export` tool.
//!
//! Pictures and PDF come from the hidden render and print windows, so they match the canvas.
//! SVG is drawn from the frame's scene (`beryl_core::scene`): real shapes and text, with
//! anything SVG cannot hold (filters, backdrop blur, rotations) cropped in as a picture and
//! named in the report.

pub mod share;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use beryl_core::scene::{Scene, SceneReport};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::documents::Workspace;
use crate::mcp::frame;
use crate::render;

pub const SCENE_JS: &str = include_str!("scene.js");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Png,
    Jpg,
    Webp,
    Avif,
    Svg,
    Pdf,
    Html,
    Jsx,
    Tailwind,
    Pptx,
    Storybook,
    Share,
    Fig,
    Tokens,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        Some(match s.trim().to_ascii_lowercase().trim_start_matches('.') {
            "png" => Format::Png,
            "jpg" | "jpeg" => Format::Jpg,
            "webp" => Format::Webp,
            "avif" => Format::Avif,
            "svg" => Format::Svg,
            "pdf" => Format::Pdf,
            "html" => Format::Html,
            "jsx" | "react" => Format::Jsx,
            "tailwind" | "jsx-tailwind" => Format::Tailwind,
            "pptx" | "powerpoint" => Format::Pptx,
            "storybook" | "stories" => Format::Storybook,
            "share" | "share-html" | "onefile" => Format::Share,
            "fig" | "figma" => Format::Fig,
            "tokens" | "dtcg" | "json" => Format::Tokens,
            _ => return None,
        })
    }

    pub fn ext(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpg => "jpg",
            Format::Webp => "webp",
            Format::Avif => "avif",
            Format::Svg => "svg",
            Format::Pdf => "pdf",
            Format::Html | Format::Share => "html",
            Format::Jsx => "tsx",
            Format::Tailwind => "tailwind.tsx",
            Format::Pptx => "pptx",
            Format::Storybook => "stories.tsx",
            Format::Fig => "fig",
            Format::Tokens => "tokens.json",
        }
    }

    fn is_picture(self) -> bool {
        matches!(self, Format::Png | Format::Jpg | Format::Webp | Format::Avif)
    }

    /// Formats that hold every frame in one file.
    fn combines(self) -> bool {
        matches!(self, Format::Pptx | Format::Share | Format::Fig | Format::Tokens)
    }
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub project: String,
    pub page: String,
    /// Frames to export, in order. Empty with `whole_project` (Share) means every page's frames.
    pub frames: Vec<String>,
    pub format: Format,
    /// Device pixels per CSS pixel for pictures (default 2).
    pub scale: Option<f64>,
    /// A width in pixels for pictures, instead of a scale.
    pub width: Option<f64>,
    /// JPG, WebP (lossy when below 100) and AVIF quality, 1–100 (default 90).
    pub quality: Option<u8>,
    /// Pictures: crop away fully transparent edges, so a shape exports at its own bounds.
    pub trim: Option<bool>,
    /// PDF: every frame in one file, a page each (default true).
    pub combine: Option<bool>,
    /// Share: every page of the project, not only this one.
    pub whole_project: Option<bool>,
    /// A file (one output) or a folder; when absent the user is asked.
    pub dest: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub files: Vec<String>,
    /// For SVG, PPTX and Figma: what came across as vector and what was cropped in as a picture.
    pub report: Option<SceneReport>,
    pub notes: Vec<String>,
    /// The user closed the save dialog.
    pub cancelled: bool,
}

fn ws(app: &AppHandle) -> Arc<Workspace> {
    app.state::<Arc<Workspace>>().inner().clone()
}

fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }) {
        // "Tide — #cards" becomes Tide-cards, not Tide----cards.
        if c == '-' && out.ends_with('-') {
            continue;
        }
        out.push(c);
    }
    let s = out.trim_matches('-').to_owned();
    if s.is_empty() { "frame".into() } else { s }
}

fn pascal(s: &str) -> String {
    let out: String = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect();
    if out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) { out } else { format!("Frame{out}") }
}

/// The frames `req` names, or every top-level frame on the page.
fn frames_of(app: &AppHandle, project: &str, page: &str, frames: &[String]) -> Result<Vec<(String, String)>, String> {
    ws(app).with(project, |p| {
        let pg = p.page(page)?;
        let ids: Vec<String> = if frames.is_empty() { pg.frames() } else { frames.to_vec() };
        let mut out = Vec::new();
        for id in ids {
            let n = pg.node(&id).ok_or_else(|| beryl_core::project::ProjectError::Invalid(format!("no layer {id}")))?;
            if n.frame.is_none() {
                return Err(beryl_core::project::ProjectError::Invalid(format!("{id} is not a frame; export frames (or use get_code for a layer)")));
            }
            out.push((id, n.name.unwrap_or_else(|| "Frame".into())));
        }
        Ok(out)
    })
}

// ---------- pictures ----------

/// The device a frame is shown in (D-280): its pictures show it too.
pub fn device_of(app: &AppHandle, project: &str, page: &str, frame_id: &str) -> Option<String> {
    ws(app).with(project, |p| Ok(p.page(page)?.node(frame_id).and_then(|n| n.link.into_iter().find(|(k, _)| k == "device").map(|(_, v)| v)))).ok().flatten()
}

/// A frame as a picture. `width` wins over `scale`.
#[allow(clippy::too_many_arguments)]
pub async fn picture(app: &AppHandle, project: &str, page: &str, frame_id: &str, fmt: Format, scale: Option<f64>, width: Option<f64>, quality: Option<u8>, trim: bool) -> Result<Vec<u8>, String> {
    let mut doc = frame::document(app, project, page, frame_id)?;
    if let Some(d) = device_of(app, project, page, frame_id) {
        crate::devices::around(&mut doc, &d);
    }
    let scale = match width {
        Some(w) if w >= 1.0 => w / doc.w.max(1.0),
        _ => scale.unwrap_or(2.0),
    };
    let png = if scale < 1.0 {
        // A surface smaller than the window minimum is cropped, not shrunk: lay the frame out at
        // 1× and let DevTools paint it smaller (the Export dialog's thumbnails).
        let loaded = doc.load(app, 1.0).await?;
        loaded.capture_clip(0.0, 0.0, doc.w, doc.h, scale.max(0.02)).await?
    } else {
        doc.load(app, scale).await?.capture().await?
    };
    let png = if trim { trim_transparent(&png)? } else { png };
    encode_picture(&png, fmt, quality.unwrap_or(90))
}

/// Crops a PNG to the bounds of its visible pixels (alpha above zero). A fully transparent
/// picture is returned unchanged.
pub fn trim_transparent(png: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > 0 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x0 > x1 || (x0 == 0 && y0 == 0 && x1 == w - 1 && y1 == h - 1) {
        return Ok(png.to_vec());
    }
    let cut = image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    let mut out = std::io::Cursor::new(Vec::new());
    cut.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Re-encodes a PNG as `fmt`.
pub fn encode_picture(png: &[u8], fmt: Format, quality: u8) -> Result<Vec<u8>, String> {
    if fmt == Format::Png {
        return Ok(png.to_vec());
    }
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let q = quality.clamp(1, 100);
    match fmt {
        Format::Jpg => {
            // JPG has no alpha: transparent areas become white, as most viewers show them.
            let rgba = img.to_rgba8();
            let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
            for (x, y, p) in rgba.enumerate_pixels() {
                let a = f32::from(p[3]) / 255.0;
                let mix = |c: u8| (f32::from(c) * a + 255.0 * (1.0 - a)).round() as u8;
                rgb.put_pixel(x, y, image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])]));
            }
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q).encode_image(&rgb).map_err(|e| e.to_string())?;
        }
        Format::Webp => {
            image::ImageEncoder::write_image(image::codecs::webp::WebPEncoder::new_lossless(&mut out), img.to_rgba8().as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
        }
        Format::Avif => {
            let rgba = img.to_rgba8();
            image::ImageEncoder::write_image(image::codecs::avif::AvifEncoder::new_with_speed_quality(&mut out, 8, q), rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
        }
        _ => return Err("not a picture format".into()),
    }
    Ok(out)
}

// ---------- the scene (SVG, PPTX, Copy for Figma) ----------

/// The frame's scene with its raster regions filled, read at 2× so crops stay sharp.
pub async fn scene(app: &AppHandle, project: &str, page: &str, frame_id: &str) -> Result<Scene, String> {
    scene_for(app, project, page, frame_id, false).await
}

/// As [`scene`]; `svg_as_pictures` turns inline SVG into pictures, for formats without SVG.
pub async fn scene_for(app: &AppHandle, project: &str, page: &str, frame_id: &str, svg_as_pictures: bool) -> Result<Scene, String> {
    let (loaded, doc) = frame::load(app, project, page, frame_id, 2.0).await?;
    let body = format!("{SCENE_JS}
return scene(d, arg)");
    let v = frame::eval(&loaded, &body, &serde_json::json!({ "maxNodes": 20000 })).await?;
    let mut sc: Scene = serde_json::from_value(v).map_err(|e| format!("could not read the frame's layers: {e}"))?;
    if svg_as_pictures && let Some(root) = &mut sc.scene {
        root.walk_mut(&mut |n| {
            if let beryl_core::scene::Node::Svg(s) = n {
                *n = beryl_core::scene::Node::Raster(beryl_core::scene::RasterNode { r: s.r.clone(), id: s.id.clone(), name: s.name.clone(), opacity: None, why: "vector icon (a picture here)".into(), src: None });
            }
        });
    }
    let regions = sc.raster_regions();
    if !regions.is_empty() {
        let scale = 2.0_f64.min(8192.0 / doc.w.max(doc.h));
        let png = loaded.capture().await?;
        let b64 = base64::engine::general_purpose::STANDARD;
        let srcs = regions
            .iter()
            .map(|r| {
                if r.w < 0.5 || r.h < 0.5 {
                    return None;
                }
                frame::crop(&png, r.x, r.y, r.w, r.h, scale).ok().map(|p| format!("data:image/png;base64,{}", b64.encode(p)))
            })
            .collect();
        sc.fill_rasters(srcs);
    }
    Ok(sc)
}

/// The fonts a scene's text uses, as `@font-face` rules, so an SVG shows its type anywhere.
fn scene_fonts(app: &AppHandle, project: &str, sc: &Scene) -> String {
    let mut fams = String::new();
    if let Some(n) = &sc.scene {
        n.walk(&mut |n| {
            if let beryl_core::scene::Node::Text(t) = n {
                fams.push_str(&t.family);
                fams.push(' ');
            }
        });
    }
    if fams.is_empty() {
        return String::new();
    }
    let dir = ws(app).with(project, |p| Ok(PathBuf::from(p.info().path))).unwrap_or_default();
    frame::font_faces_inline(app, &dir, &fams)
}

pub async fn svg(app: &AppHandle, project: &str, page: &str, frame_id: &str) -> Result<(String, SceneReport), String> {
    let sc = scene(app, project, page, frame_id).await?;
    let fonts = scene_fonts(app, project, &sc);
    Ok((beryl_core::scene::to_svg(&sc, &fonts), sc.report()))
}

// ---------- PDF ----------

const PRINT: &str = "print";
static PRINT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn print_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(w) = app.get_webview_window(PRINT) {
        return Ok(w);
    }
    // about:blank, not an app page: an app page's Content-Security-Policy header would outlive
    // the swapped-in document and block its styles. The window has no capability (no commands).
    let blank = tauri::Url::parse("about:blank").map_err(|e| e.to_string())?;
    WebviewWindowBuilder::new(app, PRINT, WebviewUrl::External(blank))
        .additional_browser_args(crate::BROWSER_ARGS)
        .title("Beryl print")
        .visible(false)
        .skip_taskbar(true)
        .decorations(false)
        .focused(false)
        .inner_size(400.0, 300.0)
        .build()
        .map_err(|e| e.to_string())
}

/// Finds the layers drawn with a backdrop blur, hides what they hold, and returns their boxes.
const GLASS_JS: &str = r#"
const out = [];
for (const el of d.querySelectorAll('[data-b-id]')) {
  const cs = d.defaultView.getComputedStyle(el);
  if (!cs.backdropFilter || cs.backdropFilter === 'none') continue;
  const r = el.getBoundingClientRect();
  if (r.width < 1 || r.height < 1) continue;
  out.push({ id: el.getAttribute('data-b-id'), x: r.x, y: r.y, w: r.width, h: r.height });
}
// The picture is the blurred backdrop and the tint only: no text, borders or shadows.
for (const g of out) {
  const el = d.querySelector(`[data-b-id="${CSS.escape(g.id)}"]`);
  el.style.setProperty('color', 'transparent', 'important');
  el.style.setProperty('border-color', 'transparent', 'important');
  el.style.setProperty('box-shadow', 'none', 'important');
  el.style.setProperty('outline', 'none', 'important');
  for (const k of el.querySelectorAll('*')) k.style.setProperty('visibility', 'hidden', 'important');
}
return out;
"#;

/// Glass and other backdrop-blurred layers of `frame`, as pictures of what they show (the print
/// engine drops backdrop blur): CSS that paints each one's picture in place of the blur.
async fn glass_css(app: &AppHandle, project: &str, page: &str, frame_id: &str, body: &str) -> Result<String, String> {
    if !body.contains("data-b-id") {
        return Ok(String::new());
    }
    let (loaded, doc) = frame::load(app, project, page, frame_id, 2.0).await?;
    let found = frame::eval(&loaded, GLASS_JS, &serde_json::Value::Null).await?;
    let list = found.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return Ok(String::new());
    }
    // Two frames for the hidden content to leave the picture.
    loaded.rescale(doc.w, doc.h, 2.0_f64.min(8192.0 / doc.w.max(doc.h))).await?;
    let png = loaded.capture().await?;
    let scale = 2.0_f64.min(8192.0 / doc.w.max(doc.h));
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut css = String::new();
    for g in list {
        let (Some(id), Some(x), Some(y), Some(w), Some(h)) = (g["id"].as_str(), g["x"].as_f64(), g["y"].as_f64(), g["w"].as_f64(), g["h"].as_f64()) else { continue };
        if let Ok(crop) = frame::crop(&png, x, y, w, h, scale) {
            css.push_str(&format!(
                "[data-b-id=\"{id}\"]{{backdrop-filter:none!important;-webkit-backdrop-filter:none!important;background:url(data:image/png;base64,{}) 0 0/100% 100% no-repeat!important}}",
                b64.encode(crop)
            ));
        }
    }
    Ok(css)
}

/// The document that prints `frames`: each frame on its own page of its own size.
fn print_document(app: &AppHandle, project: &str, page: &str, frames: &[(String, String)], glass: &str) -> Result<String, String> {
    let mut pages = String::new();
    let mut rules = String::new();
    let mut faces = String::new();
    let mut css = String::new();
    for (i, (id, _)) in frames.iter().enumerate() {
        let mut p = frame::parts(app, project, page, id)?;
        // The print page has no origin: fonts travel inside it.
        p.faces = frame::font_faces_inline(app, &ws(app).with(project, |pr| Ok(PathBuf::from(pr.info().path)))?, &format!("{} {}", p.body, p.css));
        // Tokens and fonts are the project's, shared by every frame; per-frame rules name ids.
        if i == 0 {
            faces = p.faces;
            css.push_str(&p.css);
        } else {
            for f in p.faces.split_inclusive('}') {
                if !faces.contains(f) {
                    faces.push_str(f);
                }
            }
            for rule in p.css.split_inclusive('}') {
                if rule.contains("data-b-id") && !css.contains(rule) {
                    css.push_str(rule);
                }
            }
        }
        rules.push_str(&format!("@page p{i}{{size:{}px {}px;margin:0}}", p.w, p.h));
        if i == 0 {
            rules.push_str(glass);
        }
        pages.push_str(&format!("<section class=\"bpg\" style=\"page:p{i};width:{}px;height:{}px\">{}</section>", p.w, p.h, p.body));
    }
    Ok(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:\"><style>{faces}{css}{}{rules}@page{{margin:0}}html,body{{margin:0;padding:0;height:auto!important;overflow:visible!important;background:transparent}}*{{-webkit-print-color-adjust:exact;print-color-adjust:exact}}.bpg{{position:relative;overflow:hidden;break-after:page;break-inside:avoid}}.bpg:last-child{{break-after:auto}}.bpg>*:first-child{{position:relative;box-sizing:border-box;min-height:100%;overflow:hidden;container-type:inline-size}}</style></head><body>{pages}</body></html>",
        frame::base_css(app)
    ))
}

/// Frames as one vector PDF, a page each at the frame's size. Glass and other backdrop
/// effects are drawn as pictures by the print engine (D-086).
pub async fn pdf(app: &AppHandle, project: &str, page: &str, frames: &[(String, String)]) -> Result<Vec<u8>, String> {
    // Backdrop blur, as pictures (BUILD §14 step 13: glass regions rasterized).
    let mut glass = String::new();
    for (id, _) in frames {
        let has = ws(app).with(project, |p| {
            let pg = p.page(page)?;
            Ok(pg.subtree(id).iter().any(|x| pg.node(x).is_some_and(|n| !n.mat.is_empty() || n.style.iter().any(|(k, _)| k.contains("backdrop-filter")))))
        })?;
        if has {
            glass.push_str(&glass_css(app, project, page, id, "data-b-id").await?);
        }
    }
    let html = print_document(app, project, page, frames, &glass)?;
    let _guard = PRINT_LOCK.lock().await;
    let w = print_window(app)?;
    let tree: serde_json::Value = serde_json::from_str(&render::platform::devtools(&w, "Page.getFrameTree", "{}").await?).map_err(|e| e.to_string())?;
    let frame_id = tree["frameTree"]["frame"]["id"].as_str().ok_or("the print window has no page")?.to_owned();
    let params = serde_json::json!({ "frameId": frame_id, "html": html }).to_string();
    render::platform::devtools(&w, "Page.setDocumentContent", &params).await?;
    let wait = serde_json::json!({
        "expression": "document.fonts.ready.then(() => Promise.all([...document.images].map((i) => i.decode().catch(() => 0)))).then(() => true)",
        "awaitPromise": true,
        "timeout": 15000
    });
    render::platform::devtools(&w, "Runtime.evaluate", &wait.to_string()).await?;
    let print = serde_json::json!({
        "printBackground": true,
        "preferCSSPageSize": true,
        "marginTop": 0, "marginBottom": 0, "marginLeft": 0, "marginRight": 0,
        "displayHeaderFooter": false,
        "generateTaggedPDF": true
    });
    let out: serde_json::Value = serde_json::from_str(&render::platform::devtools(&w, "Page.printToPDF", &print.to_string()).await?).map_err(|e| e.to_string())?;
    // Leave nothing of the design in the window.
    let _ = render::platform::devtools(&w, "Page.setDocumentContent", &serde_json::json!({ "frameId": frame_id, "html": "" }).to_string()).await;
    let data = out["data"].as_str().ok_or("the print engine returned no PDF")?;
    base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())
}

// ---------- code ----------

/// A frame as a standalone, semantic HTML page: clean markup, the project's tokens and fonts
/// inline, breakpoints, motion, and materials with a fallback where backdrop blur is missing.
pub fn html_page(app: &AppHandle, project: &str, page: &str, frame_id: &str) -> Result<String, String> {
    let ws = ws(app);
    let (body, w, name, extra, tokens, dir, shaders) = ws.with(project, |p| {
        let all_tokens = p.tokens();
        let pg = p.page(page)?;
        let node = pg.node(frame_id).ok_or_else(|| beryl_core::project::ProjectError::Invalid(format!("no layer {frame_id}")))?;
        let b = node.frame.ok_or_else(|| beryl_core::project::ProjectError::Invalid(format!("{frame_id} is not a frame")))?;
        let sub = pg.subtree(frame_id);
        let links: Vec<(String, Vec<(String, String)>)> = sub.iter().filter_map(|id| pg.node(id).map(|n| (id.clone(), n.link))).collect();
        let mut extra = beryl_core::motion::responsive_css(links.iter().map(|(id, l)| (id.as_str(), l.as_slice())));
        let mut shaders = Vec::new();
        for id in &sub {
            if let Some(n) = pg.node(id).filter(|n| !n.mat.is_empty()) {
                let m = beryl_core::material::resolve(&n.mat, &all_tokens);
                let sel = format!("[data-b-id=\"{id}\"]");
                extra.push_str(&beryl_core::material::export_css(&sel, &m));
                shaders.push((sel, m));
            }
        }
        let body = pg.html(frame_id, beryl_core::html::SerializeOpts { meta: true });
        Ok((body, b.w, node.name.unwrap_or_else(|| "Frame".into()), extra, p.design_css(), PathBuf::from(p.info().path), shaders))
    })?;
    // Shader layers play on the web (D-197); their still background stays as the poster.
    let player = page_player(&shaders);
    let body = crate::mcp::assets::resolve_beryl_assets(&dir, &body);
    let (body, css) = keep_ids(&body, &format!("{tokens}{extra}"));
    let code = beryl_core::codegen::generate(&body, beryl_core::codegen::Format::Html, None, Some((w, 0.0)));
    // The frame's height grows with its content on the web; only its width is fixed.
    let code = code.replacen("height: 0px; ", "", 1).replacen("; height: 0px", "", 1);
    let faces = frame::font_faces_inline(app, &dir, &format!("{code} {css}"));
    Ok(format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\n{faces}\nhtml,body{{margin:0;padding:0;-webkit-font-smoothing:antialiased}}\nbody{{font-family:Inter,system-ui,sans-serif;font-optical-sizing:auto}}\nbody>*:first-child{{position:relative;box-sizing:border-box;margin:0 auto;max-width:100%;min-height:100vh;overflow:hidden;container-type:inline-size}}\n[hidden]{{display:none!important}}\n{css}\n</style>\n</head>\n<body>\n{code}\n{player}</body>\n</html>\n",
        html_escape(&name)
    ))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The page's shader player: its selectors as [`keep_ids`] leaves the layers (`data-id`).
fn page_player(shaders: &[(String, Vec<(String, String)>)]) -> String {
    let list: Vec<(String, Vec<(String, String)>)> = shaders.iter().map(|(sel, m)| (sel.replace("[data-b-id=", "[data-id="), m.clone())).collect();
    crate::shader::player(&list)
}

/// Code drops Beryl's `data-b-*` markers; the rules that target a layer (breakpoints,
/// materials) and dark frames' token switch keep working through `data-id` and `data-theme`.
fn keep_ids(body: &str, css: &str) -> (String, String) {
    let re = regex::Regex::new(r#"data-b-id="([^"]+)""#).unwrap_or_else(|_| unreachable!());
    let used: std::collections::HashSet<String> = re.captures_iter(css).map(|c| c[1].to_owned()).collect();
    let body = re
        .replace_all(body, |c: &regex::Captures| if used.contains(&c[1]) { format!("data-b-id=\"{}\" data-id=\"{}\"", &c[1], &c[1]) } else { c[0].to_owned() })
        .replace("data-b-theme=", "data-theme=")
        .replace("data-b-hidden=\"\"", "hidden");
    let css = css.replace("[data-b-id=", "[data-id=").replace("[data-b-theme", "[data-theme");
    (body, css)
}

/// A frame as a React component file (`jsx`, or `tailwind` for Tailwind v4 classes).
pub fn component_file(app: &AppHandle, project: &str, page: &str, frame_id: &str, fmt: Format, name: &str) -> Result<String, String> {
    let f = if fmt == Format::Tailwind { beryl_core::codegen::Format::Tailwind } else { beryl_core::codegen::Format::Jsx };
    let code = ws(app).with(project, |p| p.code(page, frame_id, f))?;
    let wanted = pascal(name);
    // codegen names the component after the layer; the file uses the same PascalCase name.
    let current = code.split("export function ").nth(1).and_then(|s| s.split('(').next()).unwrap_or("").to_owned();
    Ok(if !current.is_empty() && current != wanted { code.replacen(&format!("export function {current}("), &format!("export function {wanted}("), 1) } else { code })
}

// ---------- the request ----------

async fn ask_path(app: &AppHandle, folder: bool, suggested: &str, ext: &str) -> Result<Option<PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    let app = app.clone();
    let suggested = suggested.to_owned();
    let ext = ext.rsplit('.').next().unwrap_or(ext).to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let d = app.dialog().file().set_title(if folder { "Export to a folder" } else { "Export" });
        let picked = if folder {
            d.blocking_pick_folder()
        } else {
            d.set_file_name(&suggested).add_filter(ext.to_uppercase(), &[ext.as_str()]).blocking_save_file()
        };
        picked.and_then(|p| p.into_path().ok())
    })
    .await
    .map_err(|e| e.to_string())
}

fn unique(dir: &Path, name: &str, ext: &str, taken: &mut Vec<PathBuf>) -> PathBuf {
    let mut p = dir.join(format!("{name}.{ext}"));
    let mut i = 2;
    while taken.contains(&p) || p.exists() {
        p = dir.join(format!("{name}-{i}.{ext}"));
        i += 1;
    }
    taken.push(p.clone());
    p
}

/// A DTCG dimension (`{ "value": 16, "unit": "px" }`) from CSS `16px`, `1.5rem` or `0`; `None`
/// for anything else (calc(), %, em), which has no DTCG dimension form.
fn dtcg_dimension(css: &str) -> Option<serde_json::Value> {
    let v = css.trim();
    if v == "0" {
        return Some(serde_json::json!({ "value": 0, "unit": "px" }));
    }
    let (num, unit) = if let Some(n) = v.strip_suffix("rem") {
        (n, "rem")
    } else {
        (v.strip_suffix("px")?, "px")
    };
    let n: f64 = num.trim().parse().ok()?;
    Some(serde_json::json!({ "value": n, "unit": unit }))
}

fn dtcg_number(s: &str) -> Option<serde_json::Value> {
    let n: f64 = s.trim().parse().ok()?;
    serde_json::Number::from_f64(n).map(serde_json::Value::Number)
}

/// The DTCG `$type` and `$value` for a token, or `None` when the token has no faithful DTCG form
/// (CSS shadows and Beryl materials, `calc()` sizes): those keep their CSS under `$extensions`.
fn dtcg_typed(t: &beryl_core::design::Token) -> Option<(&'static str, serde_json::Value)> {
    use beryl_core::design::TokenKind as K;
    let raw = t.light.as_str();
    match t.kind {
        K::Color => Some(("color", serde_json::Value::String(raw.to_owned()))),
        K::Dimension => dtcg_dimension(raw).map(|v| ("dimension", v)),
        K::Number => dtcg_number(raw).map(|v| ("number", v)),
        K::Font => Some(("fontFamily", serde_json::Value::String(raw.to_owned()))),
        K::Typography => {
            let ty = t.typography.as_ref()?;
            let size = dtcg_dimension(&ty.size)?;
            let mut v = serde_json::Map::new();
            v.insert("fontFamily".into(), serde_json::Value::String(ty.family.clone()));
            v.insert("fontSize".into(), size);
            v.insert(
                "fontWeight".into(),
                dtcg_number(&ty.weight).unwrap_or_else(|| serde_json::Value::String(ty.weight.clone())),
            );
            // DTCG line height is a multiplier: a px line height becomes px / font size.
            let lh = dtcg_number(&ty.line_height).or_else(|| {
                let px = ty.line_height.trim().strip_suffix("px")?.trim().parse::<f64>().ok()?;
                let fs = ty.size.trim().strip_suffix("px")?.trim().parse::<f64>().ok()?;
                (fs > 0.0).then(|| (px / fs * 1000.0).round() / 1000.0).and_then(serde_json::Number::from_f64).map(serde_json::Value::Number)
            });
            if let Some(lh) = lh {
                v.insert("lineHeight".into(), lh);
            }
            let tracking = if ty.tracking.trim() == "normal" { Some(serde_json::json!({ "value": 0, "unit": "px" })) } else { dtcg_dimension(&ty.tracking) };
            if let Some(ls) = tracking {
                v.insert("letterSpacing".into(), ls);
            }
            Some(("typography", serde_json::Value::Object(v)))
        }
        K::Shadow | K::Material | K::Other => None,
    }
}

/// Exports the project's design tokens as W3C DTCG JSON (format 2025.10). Tokens with a DTCG form
/// get `$type` and `$value`; dark values and anything without a DTCG form live under the
/// namespaced `$extensions["app.beryl"]` (`kind`, `css`, `modes`), which other tools skip.
pub fn tokens_dtcg_json(app: &AppHandle, project: &str) -> Result<String, String> {
    let tokens = ws(app).with(project, |p| Ok(p.tokens()))?;
    let mut root = serde_json::Map::new();
    for t in tokens {
        let mut entry = serde_json::Map::new();
        let mut ext = serde_json::Map::new();
        match dtcg_typed(&t) {
            Some((ty, value)) => {
                entry.insert("$type".into(), serde_json::Value::String(ty.into()));
                entry.insert("$value".into(), value);
            }
            None => {
                let kind = serde_json::to_value(t.kind).unwrap_or(serde_json::Value::Null);
                ext.insert("kind".into(), kind);
                ext.insert("css".into(), serde_json::Value::String(t.light.clone()));
            }
        }
        if let Some(desc) = t.description.clone().filter(|d| !d.is_empty()) {
            entry.insert("$description".into(), serde_json::Value::String(desc));
        }
        let dark = t.dark.clone().filter(|d| !d.is_empty());
        if dark.is_some() || !t.modes.is_empty() {
            let mut modes = serde_json::Map::from_iter([("light".to_owned(), serde_json::json!(t.light))]);
            modes.extend(dark.map(|d| ("dark".to_owned(), serde_json::json!(d))));
            modes.extend(t.modes.iter().map(|(m, v)| (m.clone(), serde_json::json!(v))));
            ext.insert("modes".into(), serde_json::Value::Object(modes));
        }
        if !ext.is_empty() {
            entry.insert("$extensions".into(), serde_json::json!({ "app.beryl": ext }));
        }
        let group = t.group.clone().unwrap_or_else(|| "tokens".into());
        let bucket = root
            .entry(group)
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if let Some(obj) = bucket.as_object_mut() {
            obj.insert(t.name.clone(), serde_json::Value::Object(entry));
        }
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(root)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod dtcg_tests {
    use super::*;

    #[test]
    fn dimensions_and_numbers_use_dtcg_forms() {
        assert_eq!(dtcg_dimension("16px"), Some(serde_json::json!({ "value": 16.0, "unit": "px" })));
        assert_eq!(dtcg_dimension("1.5rem"), Some(serde_json::json!({ "value": 1.5, "unit": "rem" })));
        assert_eq!(dtcg_dimension("0"), Some(serde_json::json!({ "value": 0, "unit": "px" })));
        assert_eq!(dtcg_dimension("calc(1px + 2%)"), None);
        assert_eq!(dtcg_dimension("50%"), None);
        assert_eq!(dtcg_number("1.25"), Some(serde_json::json!(1.25)));
        assert_eq!(dtcg_number("auto"), None);
    }
}

/// Runs an export: renders, asks where to save when `dest` is absent, writes the files.
pub async fn run(app: &AppHandle, req: ExportRequest) -> Result<ExportResult, String> {
    let fmt = req.format;
    let mut result = ExportResult::default();
    if fmt == Format::Share {
        let doc = share::build(app, &req.project, &req.page, &req.frames, req.whole_project.unwrap_or(false))?;
        let name = ws(app).with(&req.project, |p| Ok(p.info().name)).unwrap_or_else(|_| "Design".into());
        return write_one(app, &req, &format!("{} (shared)", slug(&name)), "html", doc.into_bytes(), result).await;
    }
    if fmt == Format::Tokens {
        let json = tokens_dtcg_json(app, &req.project)?;
        let name = ws(app).with(&req.project, |p| Ok(slug(&p.info().name))).unwrap_or_else(|_| "design".into());
        return write_one(app, &req, &name, fmt.ext(), json.into_bytes(), result).await;
    }
    let frames = frames_of(app, &req.project, &req.page, &req.frames)?;
    if frames.is_empty() {
        return Err("there are no frames to export on this page".into());
    }
    if fmt == Format::Pdf && req.combine.unwrap_or(true) || fmt.combines() {
        let bytes = match fmt {
            Format::Pdf => pdf(app, &req.project, &req.page, &frames).await?,
            Format::Pptx => {
                let (b, rep) = crate::export::pptx(app, &req.project, &req.page, &frames).await?;
                result.report = Some(rep);
                b
            }
            Format::Fig => {
                let (b, rep) = crate::figma::export_fig(app, &req.project, &req.page, &frames).await?;
                result.report = Some(rep);
                b
            }
            _ => unreachable!(),
        };
        let base = if frames.len() == 1 { slug(&frames[0].1) } else { ws(app).with(&req.project, |p| Ok(slug(&p.info().name))).unwrap_or_else(|_| "design".into()) };
        return write_one(app, &req, &base, fmt.ext(), bytes, result).await;
    }
    // One file per frame.
    let mut outputs: Vec<(String, Vec<u8>)> = Vec::new();
    let mut report = SceneReport::default();
    for (id, name) in &frames {
        let bytes = match fmt {
            f if f.is_picture() => picture(app, &req.project, &req.page, id, f, req.scale, req.width, req.quality, req.trim.unwrap_or(false)).await?,
            Format::Svg => {
                let (s, rep) = svg(app, &req.project, &req.page, id).await?;
                report.vector += rep.vector;
                report.rasterized.extend(rep.rasterized);
                report.truncated |= rep.truncated;
                s.into_bytes()
            }
            Format::Pdf => pdf(app, &req.project, &req.page, &[(id.clone(), name.clone())]).await?,
            Format::Html => html_page(app, &req.project, &req.page, id)?.into_bytes(),
            Format::Jsx | Format::Tailwind => component_file(app, &req.project, &req.page, id, fmt, name)?.into_bytes(),
            Format::Storybook => crate::export::storybook::stories(app, &req.project, &req.page, id, name)?.into_bytes(),
            _ => unreachable!(),
        };
        let base = if fmt.is_picture() && req.width.is_none() && req.scale.unwrap_or(2.0) != 1.0 { format!("{}@{}x", slug(name), fmt_scale(req.scale.unwrap_or(2.0))) } else if matches!(fmt, Format::Jsx | Format::Tailwind | Format::Storybook) { pascal(name) } else { slug(name) };
        outputs.push((base, bytes));
    }
    if fmt == Format::Svg {
        result.report = Some(report);
    }
    if outputs.len() == 1 {
        let (base, bytes) = outputs.remove(0);
        return write_one(app, &req, &base, fmt.ext(), bytes, result).await;
    }
    let dir = match &req.dest {
        Some(d) => PathBuf::from(d),
        None => match ask_path(app, true, "", fmt.ext()).await? {
            Some(p) => p,
            None => {
                result.cancelled = true;
                return Ok(result);
            }
        },
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut taken = Vec::new();
    for (base, bytes) in outputs {
        let path = unique(&dir, &base, fmt.ext(), &mut taken);
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        result.files.push(path.display().to_string());
    }
    Ok(result)
}

fn fmt_scale(s: f64) -> String {
    if s == s.trunc() { format!("{}", s as i64) } else { format!("{s:.2}").trim_end_matches('0').to_owned() }
}

async fn write_one(app: &AppHandle, req: &ExportRequest, base: &str, ext: &str, bytes: Vec<u8>, mut result: ExportResult) -> Result<ExportResult, String> {
    let path = match &req.dest {
        Some(d) => {
            let p = PathBuf::from(d);
            // Into a folder: a new name beside what is there, never over it. A file path the
            // caller named is theirs to replace.
            if p.is_dir() || d.ends_with('/') || d.ends_with('\\') { unique(&p, base, ext, &mut Vec::new()) } else { p }
        }
        None => match ask_path(app, false, &format!("{base}.{ext}"), ext).await? {
            Some(p) => p,
            None => {
                result.cancelled = true;
                return Ok(result);
            }
        },
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    result.files.push(path.display().to_string());
    Ok(result)
}

/// Exports frames (the Export dialog). Asks where to save unless `dest` is given.
#[tauri::command]
#[specta::specta]
pub async fn export_frames(app: AppHandle, req: ExportRequest) -> Result<ExportResult, String> {
    run(&app, req).await
}

/// A picture of a frame for the Export dialog's preview, as PNG bytes at `scale`.
#[tauri::command]
#[specta::specta]
pub async fn export_preview(app: AppHandle, project: String, page: String, frame: String, scale: f64) -> Result<Vec<u8>, String> {
    picture(&app, &project, &page, &frame, Format::Png, Some(scale.clamp(0.1, 2.0)), None, None, false).await
}

/// Opens Explorer with the exported file selected.
#[tauri::command]
#[specta::specta]
pub fn export_reveal(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(format!("{path} no longer exists"));
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer").arg(format!("/select,{}", p.display())).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub mod pptx_impl;
pub mod storybook;
pub use pptx_impl::pptx;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_player_finds_shader_layers_by_their_kept_ids() {
        let shader = vec![("kind".to_owned(), "shader".to_owned()), ("shader".to_owned(), "warp".to_owned())];
        let frost = vec![("kind".to_owned(), "frosted".to_owned())];
        let mats = vec![("[data-b-id=\"a1\"]".to_owned(), shader.clone()), ("[data-b-id=\"b2\"]".to_owned(), frost), ("[data-b-id=\"c3\"]".to_owned(), shader)];
        let p = page_player(&mats);
        // One runtime for the page, both shader layers, by the id the exported markup keeps.
        assert_eq!(p.matches("<script>").count(), 1);
        assert!(p.contains(r#"[data-id=\"a1\"]"#) && p.contains(r#"[data-id=\"c3\"]"#), "{}", &p[p.len().saturating_sub(300)..]);
        assert!(!p.contains("b2") && !p.contains("data-b-id"));
        let css = "[data-b-id=\"a1\"]{background:red}";
        let (body, _) = keep_ids(r#"<div data-b-id="a1"></div>"#, css);
        assert!(body.contains(r#"data-id="a1""#));
        assert!(page_player(&[]).is_empty());
    }

    #[test]
    fn trim_crops_to_visible_pixels() {
        let mut img = image::RgbaImage::new(10, 8);
        img.put_pixel(3, 2, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(6, 5, image::Rgba([0, 0, 0, 40]));
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let out = trim_transparent(png.get_ref()).unwrap();
        let cut = image::load_from_memory(&out).unwrap();
        assert_eq!((cut.width(), cut.height()), (4, 4));
        // Nothing visible: unchanged.
        let empty = image::RgbaImage::new(5, 5);
        let mut e = std::io::Cursor::new(Vec::new());
        empty.write_to(&mut e, image::ImageFormat::Png).unwrap();
        assert_eq!(trim_transparent(e.get_ref()).unwrap(), e.into_inner());
    }

    #[test]
    fn names_and_formats() {
        assert_eq!(Format::parse("JPEG"), Some(Format::Jpg));
        assert_eq!(Format::parse(".svg"), Some(Format::Svg));
        assert_eq!(Format::parse("nope"), None);
        assert_eq!(slug("Home / Hero (v2)"), "Home-Hero-v2");
        assert_eq!(slug("Tide — #cards"), "Tide-cards");
        assert_eq!(pascal("pricing card v2"), "PricingCardV2");
        assert_eq!(pascal("3 cols"), "Frame3Cols");
        assert_eq!(fmt_scale(1.5), "1.5");
    }

    #[test]
    fn code_keeps_the_ids_its_rules_need() {
        let (b, c) = keep_ids(r#"<div data-b-id="a" data-b-theme="dark"><p data-b-id="b">x</p></div>"#, r#"[data-b-id="a"]{color:red}[data-b-theme="dark"]{--x:1}"#);
        assert!(b.contains(r#"data-b-id="a" data-id="a""#));
        assert!(!b.contains(r#"data-id="b""#));
        assert!(b.contains("data-theme=\"dark\""));
        let (h, _) = keep_ids(r#"<p data-b-id="c" data-b-hidden="">x</p>"#, "");
        assert!(h.contains(" hidden>"), "{h}");
        assert_eq!(c, r#"[data-id="a"]{color:red}[data-theme="dark"]{--x:1}"#);
    }

    #[test]
    fn pictures_reencode() {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(4, 3, image::Rgba([10, 20, 30, 128]));
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        for f in [Format::Jpg, Format::Webp, Format::Avif] {
            let out = encode_picture(&png, f, 80).unwrap();
            let back = image::load_from_memory(&out);
            if f != Format::Avif {
                let back = back.unwrap();
                assert_eq!((back.width(), back.height()), (4, 3), "{f:?}");
            } else {
                assert!(out.len() > 20 && &out[4..8] == b"ftyp");
            }
        }
    }
}
