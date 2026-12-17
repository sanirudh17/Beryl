// SPDX-License-Identifier: AGPL-3.0-only
//! Measuring a source's taste inside Beryl (D-159), after ibelick's `extract-taste` (MIT, see
//! NOTICE): no Node, no separate Chrome.
//!
//! - **Pictures** are decoded here and reduced to a palette with shares. The file is read once;
//!   Beryl keeps neither the picture nor its path.
//! - **Websites** open in a hidden window (`measure`) that no capability names, so the page cannot
//!   reach Beryl's commands. The digest script reads what actually renders, and the first screen
//!   is captured for its palette. Only when the user allows it (each time, or always in Settings);
//!   agents only with the setting on.
//! - **Frames** load into the render window, and the same digest reads them.
//! - **Videos** are sampled by the editor (10 fps stills); their pixels and rhythm arrive here.
//!
//! Everything a page returns is data: the digest is numbers and short samples, never followed.

use std::sync::Arc;
use std::time::{Duration, Instant};

use beryl_core::taste::{self, Digest, Palette, SourceKind, Taste, TasteSource, VideoStats};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::documents::Workspace;
use crate::{AppState, render};

const USER: &str = "user:local";
const LABEL: &str = "measure";

static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Runs in the page (or the frame's document, `doc`): tallies what is actually rendered.
/// Ported from `measure.mjs` DIGEST (ibelick/skills, MIT), returning structured type uses.
pub const DIGEST: &str = r#"((doc) => {
  const win = doc.defaultView, vw = win.innerWidth
  const hex = (c) => {
    const m = c && c.match(/rgba?\(([^)]+)\)/)
    if (!m) return null
    const p = m[1].split(/[ ,\/]+/).filter(Boolean).map(Number)
    const a = p.length > 3 ? p[3] : 1
    if (a === 0) return null
    const h = '#' + p.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')
    return a < 1 ? h + ' @ ' + Math.round(a * 100) + '%' : h
  }
  const tally = () => new Map()
  const add = (m, k, w = 1, sample) => { if (k == null || k === '') return; const e = m.get(k) || { n: 0, sample }; e.n += w; if (!e.sample && sample) e.sample = sample; m.set(k, e) }
  const top = (m, n) => [...m].sort((a, b) => b[1].n - a[1].n).slice(0, n).map(([k, v]) => ({ value: k, weight: Math.round(v.n), sample: v.sample ?? null }))
  const types = new Map(), ink = tally(), fill = tally(), line = tally(), radius = tally(), shadow = tally(), space = tally(), trans = tally(), anim = tally(), grads = tally()
  for (const el of doc.body.querySelectorAll('*')) {
    const cs = win.getComputedStyle(el)
    if (cs.display === 'none' || cs.visibility === 'hidden' || +cs.opacity === 0) continue
    const r = el.getBoundingClientRect()
    if (r.width < 1 || r.height < 1) continue
    let own = ''
    for (const n of el.childNodes) if (n.nodeType === 3) own += n.textContent
    own = own.replace(/\s+/g, ' ').trim()
    if (own) {
      const fs = parseFloat(cs.fontSize)
      const t = {
        family: cs.fontFamily.split(',')[0].replace(/["']/g, '').trim(),
        size: Math.round(fs * 10) / 10,
        line: cs.lineHeight === 'normal' ? 0 : Math.round(parseFloat(cs.lineHeight) / fs * 100) / 100,
        weight: Number(cs.fontWeight) || 400,
        tracking: cs.letterSpacing === 'normal' ? 0 : Math.round(parseFloat(cs.letterSpacing) / fs * 1000) / 1000,
        tag: el.tagName.toLowerCase(),
        upper: cs.textTransform === 'uppercase',
      }
      const key = [t.family, t.size, t.line, t.weight, t.tracking, t.upper].join('|')
      const e = types.get(key) || { ...t, chars: 0, sample: own.slice(0, 48) }
      e.chars += own.length
      types.set(key, e)
      add(ink, hex(cs.color), own.length)
    }
    const area = Math.min(r.width, vw) * Math.min(r.height, 4000) / 1000
    add(fill, hex(cs.backgroundColor), area)
    if (cs.backgroundImage.includes('gradient')) add(grads, cs.backgroundImage.slice(0, 160), 1)
    for (const s of ['Top', 'Right', 'Bottom', 'Left']) if (parseFloat(cs['border' + s + 'Width']) > 0 && cs['border' + s + 'Style'] !== 'none' && hex(cs['border' + s + 'Color'])) add(line, parseFloat(cs['border' + s + 'Width']) + 'px ' + hex(cs['border' + s + 'Color']), 1)
    if (cs.borderTopLeftRadius !== '0px') add(radius, cs.borderTopLeftRadius, 1, el.tagName.toLowerCase())
    if (cs.boxShadow !== 'none') add(shadow, cs.boxShadow, 1, el.tagName.toLowerCase())
    for (const p of ['paddingTop', 'paddingBottom', 'paddingLeft', 'paddingRight', 'rowGap', 'columnGap', 'marginTop', 'marginBottom']) { const v = parseFloat(cs[p]); if (v > 0) add(space, v + 'px', 1) }
    if (cs.transitionDuration.split(',').some((d) => parseFloat(d) > 0)) add(trans, cs.transitionProperty.split(',')[0].trim() + ' ' + cs.transitionDuration.split(',')[0].trim() + ' ' + cs.transitionTimingFunction.split(/,(?![^(]*\))/)[0].trim(), 1)
    if (cs.animationName !== 'none') add(anim, cs.animationName + ' ' + cs.animationDuration + ' ' + cs.animationTimingFunction, 1)
  }
  const loaded = [...(doc.fonts || [])].filter((f) => f.status === 'loaded').map((f) => f.family.replace(/["']/g, ''))
  const drawn = [...doc.querySelectorAll('canvas, video, iframe')].reduce((sum, el) => { const r = el.getBoundingClientRect(); const w = Math.max(0, Math.min(r.right, vw) - Math.max(r.left, 0)), h = Math.max(0, Math.min(r.bottom, win.innerHeight) - Math.max(r.top, 0)); return sum + w * h }, 0)
  return JSON.stringify({
    title: doc.title, url: String(doc.location?.href || ''),
    background: hex(win.getComputedStyle(doc.body).backgroundColor) || hex(win.getComputedStyle(doc.documentElement).backgroundColor),
    colorScheme: win.getComputedStyle(doc.documentElement).colorScheme,
    fonts: [...new Set(loaded)].slice(0, 20),
    types: [...types.values()].sort((a, b) => b.chars - a.chars).slice(0, 18),
    ink: top(ink, 10), fill: top(fill, 12), lines: top(line, 8), radius: top(radius, 10), shadow: top(shadow, 8),
    gradients: top(grads, 6), spacing: top(space, 16), transitions: top(trans, 10), animations: top(anim, 8),
    drawn: Math.min(100, Math.round(drawn / (vw * win.innerHeight) * 100)),
  })
})"#;

/// Accepts an obvious consent banner once, so it does not cover every measure (from measure.mjs).
const CONSENT: &str = r#"(() => {
  const words = /^(accept( all)?|agree|allow( all)?|ok|got it|i agree|alle akzeptieren|accepter|aceptar)$/i
  for (const b of document.querySelectorAll('button, [role=button], a')) {
    const t = (b.textContent || '').replace(/\s+/g, ' ').trim()
    if (t.length < 24 && words.test(t)) { b.click(); return true }
  }
  return false
})()"#;

fn ws(app: &AppHandle) -> Arc<Workspace> {
    app.state::<Arc<Workspace>>().inner().clone()
}

/// Decodes a picture's bytes to RGBA and measures its palette.
pub fn palette_of_image(bytes: &[u8]) -> Result<(Palette, (u32, u32)), String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("that picture could not be read ({e}); use a PNG, JPEG or WebP"))?;
    let size = (img.width(), img.height());
    // Only ever smaller: upscaling would blend new colours in at the edges.
    let small = if img.width().max(img.height()) > 220 { img.thumbnail(220, 220).to_rgba8() } else { img.to_rgba8() };
    Ok((taste::palette(small.as_raw(), small.width(), small.height()), size))
}

fn file_label(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "picture".into())
}

fn name_from(label: &str) -> String {
    let stem = label.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
    let stem = stem.split(['/', '?', '#']).next().unwrap_or(stem);
    let stem = std::path::Path::new(stem).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| stem.to_owned());
    let mut s: String = stem.replace(['-', '_', '.'], " ").trim().to_owned();
    if let Some(f) = s.get_mut(..1) {
        f.make_ascii_uppercase();
    }
    if s.is_empty() { "Taste".into() } else { s.chars().take(40).collect() }
}

/// Stores a drafted taste and builds its board; tells the editor.
pub fn store(app: &AppHandle, project: &str, draft: Taste, origin: &str) -> Result<Taste, String> {
    let w = ws(app);
    let t = w.with(project, |p| p.put_taste(draft, origin))?;
    let (page, _) = w.with(project, |p| p.build_taste_board(&t.id, origin))?;
    crate::design::changed(app, project, "tastes");
    crate::design::changed(app, project, "tokens");
    let _ = app.emit_to("main", "app-command", serde_json::json!({"kind": "pages", "project": project}));
    let _ = page;
    w.with(project, |p| Ok(p.taste(&t.id).unwrap_or(t)))
}

/// A picture's taste.
pub fn extract_image(app: &AppHandle, project: &str, path: &str, name: Option<String>, origin: &str) -> Result<Taste, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("could not read {}: {e}", file_label(path)))?;
    let (p, _) = palette_of_image(&bytes)?;
    if p.colours.is_empty() {
        return Err("the picture has no opaque pixels to measure".into());
    }
    let label = file_label(path);
    let draft = taste::from_palette(&name.unwrap_or_else(|| name_from(&label)), TasteSource { kind: SourceKind::Image, label }, &p);
    store(app, project, draft, origin)
}

/// The most screenshots one `extract_taste` call measures.
const MAX_SHOTS: usize = 12;
/// Each screenshot's cell in the contact sheet, the size one picture is measured at.
const CELL: u32 = 220;

/// Lays pictures out as one contact sheet (a grid of `CELL`-sized cells, unused space
/// transparent), so `taste::palette` samples every picture evenly in both directions: a single
/// row of pixels would make its sampling step the whole sheet's length / 220, leaving a couple of
/// hundred samples for all the pictures together.
fn contact_sheet(images: &[image::RgbaImage]) -> image::RgbaImage {
    let n = images.len().max(1) as u32;
    let cols = (f64::from(n).sqrt().ceil() as u32).max(1);
    let rows = n.div_ceil(cols);
    let mut sheet = image::RgbaImage::new(cols * CELL, rows * CELL);
    for (i, img) in images.iter().enumerate() {
        let (cx, cy) = ((i as u32 % cols) * CELL, (i as u32 / cols) * CELL);
        image::imageops::overlay(&mut sheet, img, i64::from(cx), i64::from(cy));
    }
    sheet
}

/// Extracts one unified taste palette across multiple reference screenshots of an existing app.
pub fn extract_images(app: &AppHandle, project: &str, paths: &[String], name: Option<String>, origin: &str) -> Result<Taste, String> {
    if paths.is_empty() {
        return Err("pass at least one image path".into());
    }
    if paths.len() > MAX_SHOTS {
        return Err(format!("pass at most {MAX_SHOTS} screenshots ({} given): pick the ones that show every surface", paths.len()));
    }
    if paths.len() == 1 {
        return extract_image(app, project, &paths[0], name, origin);
    }
    let mut shots = Vec::with_capacity(paths.len());
    for path in paths {
        let bytes = std::fs::read(path).map_err(|e| format!("could not read {}: {e}", file_label(path)))?;
        let img = image::load_from_memory(&bytes)
            .map_err(|e| format!("{} could not be read ({e}); use PNG, JPEG or WebP", file_label(path)))?;
        // Only ever smaller: upscaling would blend new colours in at the edges.
        shots.push(if img.width().max(img.height()) > CELL { img.thumbnail(CELL, CELL).to_rgba8() } else { img.to_rgba8() });
    }
    let sheet = contact_sheet(&shots);
    let p = taste::palette(sheet.as_raw(), sheet.width(), sheet.height());
    if p.colours.is_empty() {
        return Err("the screenshots have no opaque pixels to measure".into());
    }
    let first = file_label(&paths[0]);
    let label = format!("{first} (+{} more)", paths.len() - 1);
    let draft = taste::from_palette(&name.unwrap_or_else(|| name_from(&first)), TasteSource { kind: SourceKind::Image, label }, &p);
    store(app, project, draft, origin)
}

fn site_url(raw: &str) -> Result<tauri::Url, String> {
    let raw = raw.trim();
    let with_scheme = if raw.contains("://") { raw.to_owned() } else { format!("https://{raw}") };
    let u = tauri::Url::parse(&with_scheme).map_err(|_| format!("{raw:?} is not a web address"))?;
    if u.scheme() != "https" && u.scheme() != "http" {
        return Err("only http and https addresses can be measured".into());
    }
    if u.host_str().is_none() {
        return Err(format!("{raw:?} has no host"));
    }
    Ok(u)
}

async fn wait_until(w: &tauri::WebviewWindow, expr: &str, limit: Duration) -> Result<(), String> {
    let start = Instant::now();
    let check = format!("(() => {{ try {{ return !!({expr}) }} catch (e) {{ return false }} }})()");
    loop {
        if render::platform::eval_json(w, &check).await.unwrap_or_default() == "true" {
            return Ok(());
        }
        if start.elapsed() > limit {
            return Err("the page did not finish loading in time".into());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Measures a website in the hidden window: its digest and its first screen's palette.
pub async fn measure_site(app: &AppHandle, url: &tauri::Url) -> Result<(Digest, Option<Palette>), String> {
    let _guard = LOCK.lock().await;
    if let Some(old) = app.get_webview_window(LABEL) {
        let _ = old.destroy();
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url.clone()))
        .additional_browser_args(crate::BROWSER_ARGS)
        .title("Beryl measure")
        .visible(false)
        .skip_taskbar(true)
        .decorations(false)
        .focused(false)
        .inner_size(1440.0, 900.0)
        // A measured page never opens windows or downloads anything.
        .on_navigation(|u| u.scheme() == "https" || u.scheme() == "http")
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build()
        .map_err(|e| e.to_string())?;
    let result = async {
        render::platform::prepare(&w, 1440.0, 900.0, 1.0)?;
        wait_until(&w, "document.readyState === 'complete' && document.body", Duration::from_secs(25)).await?;
        tokio::time::sleep(Duration::from_millis(900)).await;
        let _ = render::platform::eval_json(&w, CONSENT).await;
        // Scroll through once so lazy images and in-view reveals have run, then back to the top.
        let _ = render::platform::eval_json(
            &w,
            "(() => { window.__settled = false; (async () => { const h = document.documentElement.scrollHeight; for (let y = 0; y < Math.min(h, 12000); y += 700) { scrollTo(0, y); await new Promise((r) => setTimeout(r, 90)) } scrollTo(0, 0); await new Promise((r) => setTimeout(r, 400)); window.__settled = true })(); return true })()",
        )
        .await;
        let _ = wait_until(&w, "window.__settled === true", Duration::from_secs(15)).await;
        if let Ok(fonts) = render::platform::eval_json(&w, "(() => { document.fonts && document.fonts.ready.then(() => { window.__fonts = true }); return true })()").await {
            let _ = fonts;
            let _ = wait_until(&w, "window.__fonts === true", Duration::from_secs(5)).await;
        }
        let raw = render::platform::eval_json(&w, &format!("{DIGEST}(document)")).await?;
        // ExecuteScript returns the JSON string as a JSON string.
        let text: String = serde_json::from_str(&raw).map_err(|e| format!("the page could not be read: {e}"))?;
        let digest: Digest = serde_json::from_str(&text).map_err(|e| format!("the page could not be read: {e}"))?;
        let shot = render::platform::capture(&w).await.ok().and_then(|png| palette_of_image(&png).ok()).map(|(p, _)| p);
        Ok::<_, String>((digest, shot))
    }
    .await;
    let _ = w.destroy();
    result
}

pub async fn extract_site(app: &AppHandle, project: &str, raw_url: &str, name: Option<String>, origin: &str) -> Result<Taste, String> {
    let u = site_url(raw_url)?;
    let (digest, shot) = measure_site(app, &u).await?;
    let label = u.host_str().unwrap_or_default().trim_start_matches("www.").to_owned();
    let draft = taste::from_digest(&name.unwrap_or_else(|| name_from(&label)), TasteSource { kind: SourceKind::Url, label }, &digest, shot.as_ref());
    store(app, project, draft, origin)
}

/// A frame's taste: its static document in the render window, read by the same digest.
/// A frame's static document, as the render window takes it.
pub struct FrameSource<'a> {
    pub name: &'a str,
    pub html: &'a str,
    pub w: f64,
    pub h: f64,
}

/// What a frame renders (the digest) and its palette, from the render window.
pub async fn digest_frame(app: &AppHandle, f: &FrameSource<'_>) -> Result<(Digest, Option<Palette>), String> {
    let loaded = render::load(app, f.html, f.w.max(1.0), f.h.max(1.0), 1.0).await?;
    let v = loaded.eval(&format!("{DIGEST}(window.__doc())")).await?;
    let text = v.as_str().ok_or("the frame could not be read")?;
    let digest: Digest = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let shot = loaded.capture().await.ok().and_then(|png| palette_of_image(&png).ok()).map(|(p, _)| p);
    Ok((digest, shot))
}

pub async fn extract_frame(app: &AppHandle, project: &str, f: FrameSource<'_>, name: Option<String>, origin: &str) -> Result<Taste, String> {
    let frame_name = f.name;
    let (digest, shot) = digest_frame(app, &f).await?;
    let draft = taste::from_digest(&name.unwrap_or_else(|| frame_name.to_owned()), TasteSource { kind: SourceKind::Frame, label: frame_name.to_owned() }, &digest, shot.as_ref());
    store(app, project, draft, origin)
}

// ---------- commands ----------

/// Extracts the taste of a picture file.
#[tauri::command]
#[specta::specta]
pub fn taste_extract_image(app: AppHandle, cm: crate::collab::Cm<'_>, project: String, path: String, name: Option<String>) -> Result<Taste, String> {
    cm.ensure_can_edit_nodes(&project)?;
    extract_image(&app, &project, &path, name, USER)
}

/// Extracts the taste of a website. `allow` is the user's yes for this one measure; without it,
/// the "Measure websites" setting must be on.
#[tauri::command]
#[specta::specta]
pub async fn taste_extract_site(app: AppHandle, project: String, url: String, name: Option<String>, allow: bool) -> Result<Taste, String> {
    app.state::<Arc<crate::collab::CollabManager>>().ensure_can_edit_nodes(&project)?;
    if !allow && !app.state::<Arc<AppState>>().measure_sites() {
        return Err("measuring websites is off: allow it for this site, or turn on Settings → Measure websites".into());
    }
    extract_site(&app, &project, &url, name, USER).await
}

/// Extracts the taste of a frame from its static document (built by the editor, like a render).
#[tauri::command]
#[specta::specta]
pub async fn taste_extract_frame(app: AppHandle, project: String, frame_name: String, html: String, width: f64, height: f64, name: Option<String>) -> Result<Taste, String> {
    app.state::<Arc<crate::collab::CollabManager>>().ensure_can_edit_nodes(&project)?;
    extract_frame(&app, &project, FrameSource { name: &frame_name, html: &html, w: width, h: height }, name, USER).await
}

/// Extracts the taste of a picture or a video from pixels the editor decoded (a picture scaled
/// to at most 220 px a side; a video's stills stacked), and for a video its rhythm. Beryl never
/// receives the file itself.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)] // a Tauri command: arguments are the IPC payload
pub fn taste_extract_pixels(
    app: AppHandle,
    cm: crate::collab::Cm<'_>,
    project: String,
    label: String,
    name: Option<String>,
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    video: Option<VideoStats>,
) -> Result<Taste, String> {
    cm.ensure_can_edit_nodes(&project)?;
    if width == 0 || height == 0 || pixels.len() < (width as usize) * (height as usize) * 4 {
        return Err("the picture could not be read".into());
    }
    let p = taste::palette(&pixels, width, height);
    if p.colours.is_empty() {
        return Err("the picture has no opaque pixels to measure".into());
    }
    let label = file_label(&label);
    let name = name.unwrap_or_else(|| name_from(&label));
    let draft = match &video {
        Some(v) => taste::from_video(&name, TasteSource { kind: SourceKind::Video, label }, &p, v),
        None => taste::from_palette(&name, TasteSource { kind: SourceKind::Image, label }, &p),
    };
    store(&app, &project, draft, USER)
}

/// Saves edits to a taste (values, rules, name).
#[tauri::command]
#[specta::specta]
pub fn taste_put(app: AppHandle, cm: crate::collab::Cm<'_>, project: String, taste: Taste) -> Result<Taste, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws(&app).with(&project, |p| p.put_taste(taste, USER))?;
    crate::design::changed(&app, &project, "tastes");
    crate::design::changed(&app, &project, "tokens");
    Ok(t)
}

#[tauri::command]
#[specta::specta]
pub fn taste_remove(app: AppHandle, cm: crate::collab::Cm<'_>, project: String, id: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws(&app).with(&project, |p| p.remove_taste(&id, USER))?;
    crate::design::changed(&app, &project, "tastes");
    crate::design::changed(&app, &project, "tokens");
    Ok(())
}

/// Makes a taste the project's (agents design in it), or none.
#[tauri::command]
#[specta::specta]
pub fn taste_activate(app: AppHandle, cm: crate::collab::Cm<'_>, project: String, id: Option<String>) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws(&app).with(&project, |p| p.set_active_taste(id.as_deref(), USER))?;
    crate::design::changed(&app, &project, "tastes");
    Ok(())
}

/// Applies a taste to frames (or clears theirs with `None`).
#[tauri::command]
#[specta::specta]
pub fn taste_apply(app: AppHandle, cm: crate::collab::Cm<'_>, project: String, page: String, frames: Vec<String>, id: Option<String>) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws(&app).with(&project, |p| p.apply_taste_to_frames(&page, &frames, id.as_deref(), USER))
}

/// Rebuilds a taste's board from its current values and rules; returns its page.
#[tauri::command]
#[specta::specta]
pub fn taste_board(app: AppHandle, cm: crate::collab::Cm<'_>, project: String, id: String) -> Result<String, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let (page, _) = ws(&app).with(&project, |p| p.build_taste_board(&id, USER))?;
    crate::design::changed(&app, &project, "tastes");
    let _ = app.emit_to("main", "app-command", serde_json::json!({"kind": "pages", "project": project}));
    Ok(page)
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignMd {
    pub path: String,
    pub text: String,
}

/// Writes DESIGN.md (beside the project, or at `path`) and returns it.
#[tauri::command]
#[specta::specta]
pub fn design_md_export(app: AppHandle, project: String, path: Option<String>) -> Result<DesignMd, String> {
    write_design_md(&app, &project, path.as_deref())
}

pub fn write_design_md(app: &AppHandle, project: &str, path: Option<&str>) -> Result<DesignMd, String> {
    let (text, dir) = ws(app).with(project, |p| Ok((p.design_md(), std::path::PathBuf::from(p.info().path))))?;
    let target = match path.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => {
            let p = std::path::PathBuf::from(p);
            if p.is_dir() { p.join("DESIGN.md") } else { p }
        }
        None => {
            let base = if dir.is_dir() { dir } else { dir.parent().map(|d| d.to_path_buf()).unwrap_or(dir) };
            base.join("DESIGN.md")
        }
    };
    std::fs::write(&target, &text).map_err(|e| format!("could not write {}: {e}", target.display()))?;
    Ok(DesignMd { path: target.display().to_string(), text })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Several screenshots are measured as a grid, so every one of them is sampled densely and a
    /// colour only one screenshot shows still makes the palette (a single 1-pixel row sampled
    /// only ~220 pixels across all of them).
    #[test]
    fn screenshots_are_sampled_evenly_on_a_contact_sheet() {
        let solid = |c: [u8; 3], w: u32, h: u32| image::RgbaImage::from_pixel(w, h, image::Rgba([c[0], c[1], c[2], 255]));
        let shots = vec![solid([250, 250, 250], 220, 140), solid([250, 250, 250], 220, 140), solid([20, 90, 220], 220, 140)];
        let sheet = contact_sheet(&shots);
        assert_eq!((sheet.width(), sheet.height()), (440, 440), "2×2 grid of 220 px cells");
        let p = taste::palette(sheet.as_raw(), sheet.width(), sheet.height());
        let hexes: Vec<String> = p.colours.iter().map(|c| c.hex.to_lowercase()).collect();
        assert!(hexes.iter().any(|h| h == "#145adc"), "the third screenshot's blue is measured: {hexes:?}");
        assert!(hexes.iter().any(|h| h == "#fafafa"), "{hexes:?}");
    }

    #[test]
    fn names_and_addresses() {
        assert_eq!(name_from("www.linear.app"), "Linear");
        assert_eq!(name_from("night_poster.png"), "Night poster");
        assert!(site_url("example.com").is_ok());
        assert!(site_url("file:///c:/x").is_err());
        assert!(site_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn a_png_has_a_palette() {
        let mut img = image::RgbaImage::new(40, 20);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = if x < 30 { image::Rgba([250, 250, 250, 255]) } else { image::Rgba([20, 90, 200, 255]) };
        }
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let (p, size) = palette_of_image(&png).unwrap();
        assert_eq!(size, (40, 20));
        assert_eq!(p.colours[0].hex, "#fafafa");
        assert!((p.colours[0].share - 75.0).abs() < 1.0);
    }
}
