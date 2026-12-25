// SPDX-License-Identifier: AGPL-3.0-only
//! Frames as static documents for the render window, and the reads only a browser engine can
//! answer: computed styles, CSS selector queries, layout problems, screenshots.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::{Mcp, assets};
use crate::documents::Workspace;
use crate::render::{self, Loaded};

const CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:";

/// A frame's static document and its size in CSS pixels.
pub struct FrameDoc {
    pub html: String,
    pub w: f64,
    pub h: f64,
    /// Draws the frame's shader layers into it once it is loaded (see [`FrameDoc::load`]).
    pub stills: Option<String>,
}

impl FrameDoc {
    /// Loads the frame in the render window, with its shader layers drawn (D-197): the document's
    /// CSP keeps scripts out, so the render page draws them into it.
    pub async fn load(&self, app: &AppHandle, scale: f64) -> Result<Loaded, String> {
        let loaded = render::load(app, &self.html, self.w, self.h, scale).await?;
        if let Some(js) = &self.stills {
            loaded.eval(js).await?;
            // The stills' images decode, then paint, before anything captures.
            loaded.until("window.__stills === true").await?;
            loaded.painted().await?;
        }
        Ok(loaded)
    }
}

/// A frame's pieces: its `@font-face` rules, its CSS (tokens, motions, breakpoints, materials),
/// its body HTML (with `data-b-*` markers) and its size.
pub struct FrameParts {
    pub faces: String,
    pub css: String,
    pub body: String,
    pub w: f64,
    pub h: f64,
    pub name: String,
    pub stills: Option<String>,
}

/// Builds the document for `frame` on `page`. Layers keep their `data-b-id`, so reads can map
/// what the browser sees back to ids.
pub fn document(app: &AppHandle, project: &str, page: &str, frame: &str) -> Result<FrameDoc, String> {
    let p = parts(app, project, page, frame)?;
    Ok(FrameDoc { html: wrap(app, &p.faces, &p.css, &p.body), w: p.w, h: p.h, stills: p.stills })
}

/// A static document around one frame's markup, where no script runs.
pub fn wrap(app: &AppHandle, faces: &str, css: &str, body: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\"><style>{faces}{css}{}body>*:first-child{{position:relative;box-sizing:border-box;min-height:100%;overflow:hidden;container-type:inline-size}}</style></head><body>{body}</body></html>",
        base_css(app)
    )
}

/// The frame runtime's base styles (the same reset the canvas uses).
pub fn base_css(app: &AppHandle) -> String {
    app.state::<Arc<Mcp>>().assets().base_css.clone()
}

/// The pieces of `frame`'s document (see [`FrameParts`]).
pub fn parts(app: &AppHandle, project: &str, page: &str, frame: &str) -> Result<FrameParts, String> {
    let ws = app.state::<Arc<Workspace>>();
    let (body, b, name, project_dir, tokens, shaders) = ws.with(project, |p| {
        let tokens = format!("{}{}", p.design_css(), beryl_core::motion::SETTLED_CSS);
        let all_tokens = p.tokens();
        let pg = p.page(page)?;
        let node = pg.node(frame).ok_or_else(|| beryl_core::project::ProjectError::Invalid(format!("no layer {frame}")))?;
        let b = node.frame.ok_or_else(|| beryl_core::project::ProjectError::Invalid(format!("{frame} is not a frame")))?;
        let name = node.name.clone().unwrap_or_else(|| "Frame".into());
        // Breakpoint overrides as container queries on the frame root (D-162).
        let nodes: Vec<(String, Vec<(String, String)>)> = pg.subtree(frame).into_iter().filter_map(|id| pg.node(&id).map(|n| (id, n.link))).collect();
        let responsive = beryl_core::motion::responsive_css(nodes.iter().map(|(id, l)| (id.as_str(), l.as_slice())));
        // Materials as their fallback CSS (D-165): glass draws as frost in screenshots.
        let mats: Vec<(String, Vec<(String, String)>)> = pg.subtree(frame).into_iter().filter_map(|id| pg.node(&id).filter(|n| !n.mat.is_empty()).map(|n| (id, n.mat))).collect();
        let materials = beryl_core::material::css(mats.iter().map(|(id, m)| (id.as_str(), m.as_slice())), &all_tokens);
        let tokens = format!("{tokens}{responsive}{materials}");
        let shaders: Vec<(String, Vec<(String, String)>)> = mats.iter().map(|(id, m)| (format!("[data-b-id=\"{id}\"]"), beryl_core::material::resolve(m, &all_tokens))).collect();
        Ok((pg.html(frame, beryl_core::html::SerializeOpts { meta: true }), b, name, PathBuf::from(p.info().path), tokens, shaders))
    })?;
    let body = assets::resolve_beryl_assets(&project_dir, &body);
    let faces = font_faces(app, &project_dir, &format!("{body} {tokens}"));
    Ok(FrameParts { faces, css: tokens, body, w: b.w, h: b.h, name, stills: crate::shader::stills(&shaders) })
}

/// As [`font_faces`], with every font inlined as a data URL, for files that leave Beryl.
pub fn font_faces_inline(app: &AppHandle, project_dir: &std::path::Path, text: &str) -> String {
    let faces = font_faces(app, project_dir, text);
    let re = regex::Regex::new(r"url\((https?://[^)]+|tauri://[^)]+)\)").unwrap_or_else(|_| unreachable!());
    re.replace_all(&faces, |c: &regex::Captures| match inline_font(app, &c[1]) {
        Some(d) => format!("url({d})"),
        None => c[0].to_owned(),
    })
    .into_owned()
}

/// A bundled font's bytes as a data URL: from the app's assets in a release build, from the dev
/// server in development. Cached per URL.
fn inline_font(app: &AppHandle, url: &str) -> Option<String> {
    use base64::Engine;
    static CACHE: std::sync::Mutex<Option<std::collections::HashMap<String, String>>> = std::sync::Mutex::new(None);
    if let Some(hit) = CACHE.lock().ok()?.get_or_insert_with(Default::default).get(url) {
        return Some(hit.clone());
    }
    let path = url.split_once("://").map(|(_, r)| r).and_then(|r| r.split_once('/')).map(|(_, p)| format!("/{p}"))?;
    let bytes = match app.asset_resolver().get(path.clone()) {
        Some(a) => a.bytes().to_vec(),
        None if url.starts_with("http://localhost") || url.starts_with("http://127.0.0.1") => {
            let mut body = ureq::get(url).call().ok()?.into_body();
            body.with_config().limit(16 << 20).read_to_vec().ok()?
        }
        None => return None,
    };
    let mime = if path.ends_with(".woff2") { "font/woff2" } else if path.ends_with(".woff") { "font/woff" } else { "font/ttf" };
    let d = format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes));
    CACHE.lock().ok()?.get_or_insert_with(Default::default).insert(url.to_owned(), d.clone());
    Some(d)
}

/// `@font-face` rules for the families `text` names, plus the default. Bundled fonts point at
/// the app's own URLs (fine inside Beryl); project fonts are data URLs.
pub fn font_faces(app: &AppHandle, project_dir: &std::path::Path, text: &str) -> String {
    let render_assets = app.state::<Arc<Mcp>>().assets();
    let lower = text.to_ascii_lowercase();
    let mut faces = String::new();
    for f in &render_assets.fonts {
        if f.family == "Inter" || lower.contains(&f.family.to_ascii_lowercase()) {
            faces.push_str(&format!(
                "@font-face{{font-family:\"{}\";src:url({}) format(\"woff2\");font-weight:{};font-style:{};font-display:block}}",
                f.family, f.url, f.weight, f.style
            ));
        }
    }
    for pf in assets::list_project_fonts(project_dir) {
        if lower.contains(&pf.family.to_ascii_lowercase()) {
            faces.push_str(&format!(
                "@font-face{{font-family:\"{}\";src:url({});font-weight:{};font-style:{};font-display:block}}",
                pf.family.replace('"', ""),
                pf.data_url,
                pf.weight,
                pf.style
            ));
        }
    }
    faces
}

/// Loads a frame into the render window at `scale`.
pub async fn load(app: &AppHandle, project: &str, page: &str, frame: &str, scale: f64) -> Result<(Loaded, FrameDoc), String> {
    let doc = document(app, project, page, frame)?;
    let loaded = doc.load(app, scale).await?;
    Ok((loaded, doc))
}

/// Runs `body` as a function of `d` (the design's document) in the render window.
pub async fn eval(loaded: &Loaded, body: &str, arg: &Value) -> Result<Value, String> {
    let script = format!("(() => {{ const d = window.__doc(); const arg = {arg}; {body} }})()");
    loaded.eval(&script).await
}

/// The element's box in frame coordinates, or none if it is not rendered.
pub const RECT: &str = r#"
const el = d.querySelector(`[data-b-id="${CSS.escape(arg)}"]`);
if (!el) return null;
const r = el.getBoundingClientRect();
return { x: r.x, y: r.y, w: r.width, h: r.height };
"#;

pub const COMPUTED: &str = r#"
const el = d.querySelector(`[data-b-id="${CSS.escape(arg.id)}"]`);
if (!el) return null;
const cs = d.defaultView.getComputedStyle(el);
const out = {};
const props = arg.props && arg.props.length ? arg.props : ['display','position','width','height','margin','padding','gap','flex-direction','align-items','justify-content','font-family','font-size','font-weight','line-height','letter-spacing','color','background-color','border','border-radius','box-shadow','opacity'];
for (const p of props) out[p] = cs.getPropertyValue(p);
const r = el.getBoundingClientRect();
out['(box)'] = `${Math.round(r.x)},${Math.round(r.y)} ${Math.round(r.width)}×${Math.round(r.height)}`;
return out;
"#;

pub const QUERY: &str = r#"
let list;
try { list = [...d.querySelectorAll(arg.selector)]; } catch (e) { return { error: String(e.message || e) }; }
const out = [];
for (const el of list) {
  const id = el.closest('[data-b-id]')?.getAttribute('data-b-id');
  if (!id || out.some((o) => o.id === id)) continue;
  const r = el.getBoundingClientRect();
  out.push({ id, tag: el.tagName.toLowerCase(), name: el.getAttribute('data-b-name') || undefined, box: `${Math.round(r.width)}×${Math.round(r.height)}`, text: (el.innerText || '').trim().slice(0, 60) || undefined });
  if (out.length >= arg.limit) break;
}
return { count: list.length, nodes: out };
"#;

/// The layers a selector matches for `set_styles_matching`: only elements that are layers
/// themselves (an inline text run or an SVG part is not restyled through its parent layer), inside
/// `arg.scope` when given. `skipped` counts matches that are not layers.
pub const MATCH: &str = r#"
let list;
try { list = [...d.querySelectorAll(arg.selector)]; } catch (e) { return { error: String(e.message || e) }; }
const scope = arg.scope ? d.querySelector(`[data-b-id="${CSS.escape(arg.scope)}"]`) : null;
if (arg.scope && !scope) return { error: `no layer ${arg.scope} in this frame` };
const ids = [];
let skipped = 0;
for (const el of list) {
  if (scope && !scope.contains(el)) continue;
  const id = el.getAttribute('data-b-id');
  if (id) ids.push(id); else skipped++;
}
return { ids, skipped };
"#;

/// The layers under a point of the frame (frame pixels), deepest first: what an agent sees at
/// x,y in a screenshot. Clicks pass through `pointer-events: none` in the page, not here.
pub const AT: &str = r#"
const f = d.body.firstElementChild;
if (!f) return { at: [arg.x, arg.y], layers: [] };
const fr = f.getBoundingClientRect();
const px = fr.left + arg.x, py = fr.top + arg.y;
if (arg.x < 0 || arg.y < 0 || arg.x > fr.width || arg.y > fr.height) return { at: [arg.x, arg.y], layers: [], note: `outside the frame (${Math.round(fr.width)}×${Math.round(fr.height)})` };
const layers = [];
for (const el of d.elementsFromPoint(px, py)) {
  const l = el.closest('[data-b-id]');
  if (!l || !f.contains(l) && l !== f) continue;
  const id = l.getAttribute('data-b-id');
  if (layers.some((o) => o.id === id)) continue;
  const r = l.getBoundingClientRect();
  const text = (l.innerText || '').trim().replace(/\s+/g, ' ').slice(0, 60) || undefined;
  layers.push({ id, tag: l.tagName.toLowerCase(), name: l.getAttribute('data-b-name') || undefined, box: `${Math.round(r.left - fr.left)},${Math.round(r.top - fr.top)} ${Math.round(r.width)}×${Math.round(r.height)}`, text });
  if (layers.length >= arg.limit) break;
}
return { at: [arg.x, arg.y], layers };
"#;

/// The frame's content size, for sizing a generated frame to what it holds.
pub const CONTENT_SIZE: &str = r#"
const f = d.body.firstElementChild;
if (!f) return null;
return { w: f.scrollWidth, h: f.scrollHeight };
"#;

/// Problems a person would see: content past the frame, clipped or tiny text, siblings on top of
/// each other, low contrast. And the design in use: fonts, sizes, colours.
pub const INSPECT: &str = r#"
const frame = d.body.firstElementChild;
if (!frame) return { problems: [], design: {} };
const fr = frame.getBoundingClientRect();
const win = d.defaultView;
const problems = [];
const fonts = {}, sizes = {}, colors = {}, fills = {}, radii = {};
const bump = (m, k) => { if (k) m[k] = (m[k] || 0) + 1; };
const idOf = (el) => el.getAttribute('data-b-id');
const parse = (c) => { const m = c.match(/rgba?\(([^)]+)\)/); if (!m) return null; const p = m[1].split(/[ ,\/]+/).filter(Boolean).map(Number); return { r: p[0], g: p[1], b: p[2], a: p.length > 3 ? p[3] : 1 }; };
const lum = (c) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b); };
// The colour behind a layer: translucent fills (glass) laid over the first opaque one below them;
// unknown (null) when a picture or gradient is in the way.
const bgOf = (el) => {
  const layers = [];
  let base = { r: 255, g: 255, b: 255, a: 1 };
  for (let e = el; e; e = e.parentElement) {
    const st = win.getComputedStyle(e);
    const c = parse(st.backgroundColor);
    if (c && c.a >= 0.99) { base = c; break; }
    if (st.backgroundImage !== 'none') return null;
    if (c && c.a > 0) layers.push(c);
  }
  for (let i = layers.length - 1; i >= 0; i--) {
    const c = layers[i];
    base = { r: c.r * c.a + base.r * (1 - c.a), g: c.g * c.a + base.g * (1 - c.a), b: c.b * c.a + base.b * (1 - c.a), a: 1 };
  }
  return base;
};
// Whether a parent between the layer and the frame clips it inside the frame: what spills past
// such a parent is never seen. Decoration cropped that way (a wallpaper band, a glow) is meant;
// a layer with text cropped that way is still reported, since words are lost.
const clippedInside = (el) => {
  for (let e = el.parentElement; e && e !== frame; e = e.parentElement) {
    const st = win.getComputedStyle(e);
    if (st.overflowX !== 'visible' || st.overflowY !== 'visible') {
      const p = e.getBoundingClientRect();
      if (p.left >= fr.left - 1 && p.top >= fr.top - 1 && p.right <= fr.right + 1 && p.bottom <= fr.bottom + 1) return true;
    }
  }
  return false;
};
// Text a layer owns: its text nodes and those in inline runs (spans, links), not in child layers.
const ownText = (el) => [...el.childNodes].some((n) => (n.nodeType === 3 && n.textContent.trim()) || (n.nodeType === 1 && !n.getAttribute('data-b-id') && ownText(n)));
const els = [...frame.querySelectorAll('[data-b-id]')];
for (const el of els) {
  const cs = win.getComputedStyle(el);
  if (cs.display === 'none' || cs.visibility === 'hidden') continue;
  const r = el.getBoundingClientRect();
  const id = idOf(el);
  if (r.width > 0 && r.height > 0 && (r.right > fr.right + 1 || r.bottom > fr.bottom + 1 || r.left < fr.left - 1 || r.top < fr.top - 1) && !(clippedInside(el) && !el.textContent.trim())) {
    problems.push({ kind: 'overflow', id, detail: `extends past the frame (${Math.round(r.x - fr.x)},${Math.round(r.y - fr.y)} ${Math.round(r.width)}×${Math.round(r.height)} in a ${Math.round(fr.width)}×${Math.round(fr.height)} frame)` });
  }
  const hasText = ownText(el);
  if (hasText) {
    bump(fonts, cs.fontFamily.split(',')[0].replace(/["']/g, '').trim());
    bump(sizes, `${cs.fontSize}/${cs.lineHeight} ${cs.fontWeight}`);
    bump(colors, cs.color);
    // Cut short on purpose: one line ending in an ellipsis, or a line clamp.
    const meant = (cs.textOverflow === 'ellipsis' && el.scrollHeight <= el.clientHeight + 1) || (cs.webkitLineClamp && cs.webkitLineClamp !== 'none');
    if ((el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1) && cs.overflow !== 'visible' && !meant) {
      problems.push({ kind: 'clipped-text', id, detail: `text is cut off (${el.scrollWidth}×${el.scrollHeight} of content in ${el.clientWidth}×${el.clientHeight})` });
    }
    if (parseFloat(cs.fontSize) < 11) problems.push({ kind: 'tiny-text', id, detail: `font-size ${cs.fontSize}` });
    const fg = parse(cs.color), bg = bgOf(el);
    if (fg && bg) {
      const a = lum(fg), b = lum(bg);
      const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      const large = parseFloat(cs.fontSize) >= 24 || (parseFloat(cs.fontSize) >= 18.66 && Number(cs.fontWeight) >= 700);
      if (ratio < (large ? 3 : 4.5)) problems.push({ kind: 'low-contrast', id, detail: `contrast ${ratio.toFixed(2)}:1 (needs ${large ? 3 : 4.5}:1)` });
    }
  }
  const bgc = parse(cs.backgroundColor);
  if (bgc && bgc.a > 0) bump(fills, cs.backgroundColor);
  if (cs.borderRadius !== '0px') bump(radii, cs.borderRadius);
}
// Siblings in flow that overlap (negative margins, fixed sizes that do not fit).
for (const el of [frame, ...els]) {
  const kids = [...el.children].filter((k) => idOf(k) && !['absolute', 'fixed'].includes(win.getComputedStyle(k).position));
  for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) {
    const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect();
    const w = Math.min(a.right, b.right) - Math.max(a.left, b.left), h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
    if (w > 2 && h > 2) problems.push({ kind: 'overlap', id: idOf(kids[i]), detail: `overlaps ${idOf(kids[j])} by ${Math.round(w)}×${Math.round(h)}` });
  }
}
// Pictures that did not load, or images/SVGs stretched out of aspect ratio.
const layerOf = (el) => (el.closest('[data-b-id]') || frame);
for (const img of frame.querySelectorAll('img')) {
  const cs = win.getComputedStyle(img);
  if (cs.display === 'none' || cs.visibility === 'hidden') continue;
  if (img.complete && img.naturalWidth === 0) {
    const src = img.getAttribute('src') || '';
    problems.push({ kind: 'broken-image', id: idOf(layerOf(img)), detail: src ? `the picture did not load (${src.slice(0, 40)}…)` : 'no picture: its src was refused (only beryl-asset:ID or a data:image URL load; see the write\'s dropped list) — inline the <svg> or insert_asset' });
  } else if (img.complete && img.naturalWidth > 0 && img.naturalHeight > 0) {
    const r = img.getBoundingClientRect();
    if (r.width > 2 && r.height > 2 && (cs.objectFit === 'fill' || !cs.objectFit)) {
      const rendered = r.width / r.height, natural = img.naturalWidth / img.naturalHeight;
      const ratio = Math.max(rendered / natural, natural / rendered);
      if (ratio > 1.15) {
        problems.push({ kind: 'image-distorted', id: idOf(layerOf(img)), detail: `image is stretched (${Math.round(r.width)}×${Math.round(r.height)} rendered vs ${img.naturalWidth}×${img.naturalHeight} natural): set object-fit: cover or match its natural aspect ratio` });
      }
    }
  }
}
// Inline SVGs: with the default preserveAspectRatio a box out of proportion with the viewBox does
// not stretch the drawing, it shrinks it to the short side and leaves empty space beside it (an
// icon squeezed by flex, drawn small and off-centre). preserveAspectRatio="none" does stretch it:
// only icon-sized ones are flagged, since stretched sparklines and dividers are drawn that way.
for (const svg of frame.querySelectorAll('svg')) {
  if (svg.parentElement && svg.parentElement.closest('svg')) continue;
  const cs = win.getComputedStyle(svg);
  if (cs.display === 'none' || cs.visibility === 'hidden') continue;
  const vb = (svg.getAttribute('viewBox') || '').trim().split(/[\s,]+/).map(Number);
  if (vb.length !== 4 || !(vb[2] > 0) || !(vb[3] > 0)) continue;
  const r = svg.getBoundingClientRect();
  if (r.width <= 2 || r.height <= 2) continue;
  const rendered = r.width / r.height, intrinsic = vb[2] / vb[3];
  const ratio = Math.max(rendered / intrinsic, intrinsic / rendered);
  if (ratio <= 1.18) continue;
  const icon = Math.max(r.width, r.height) <= 64;
  const stretch = (svg.getAttribute('preserveAspectRatio') || '').trim().toLowerCase() === 'none';
  if (stretch && icon) {
    problems.push({ kind: 'svg-distorted', id: idOf(layerOf(svg)), detail: `icon stretched out of shape (${Math.round(r.width)}×${Math.round(r.height)} rendered vs viewBox ${vb[2]}×${vb[3]} with preserveAspectRatio="none"): drop preserveAspectRatio or size it to the viewBox's proportions` });
  } else if (!stretch && icon) {
    problems.push({ kind: 'svg-squished', id: idOf(layerOf(svg)), detail: `icon box ${Math.round(r.width)}×${Math.round(r.height)} is out of proportion with its viewBox ${vb[2]}×${vb[3]}, so it draws smaller and off-centre: give it width and height in the viewBox's proportions and flex-shrink: 0` });
  }
}
// A heading whose last word sits alone on its line.
for (const el of els) {
  const cs = win.getComputedStyle(el);
  if (parseFloat(cs.fontSize) < 24 || !ownText(el)) continue;
  const walker = d.createTreeWalker(el, 4);
  let last = null;
  for (let n = walker.nextNode(); n; n = walker.nextNode()) if (n.textContent.trim()) last = n;
  if (!last) continue;
  const t = last.textContent.replace(/\s+$/, '');
  const cut = t.lastIndexOf(' ');
  if (cut < 1) continue;
  const word = d.createRange(); word.setStart(last, cut + 1); word.setEnd(last, t.length);
  const before = d.createRange(); before.setStart(last, Math.max(0, cut - 1)); before.setEnd(last, cut);
  const a = word.getBoundingClientRect(), b = before.getBoundingClientRect();
  if (a.height && b.height && a.top > b.top + b.height / 2) problems.push({ kind: 'orphan-word', id: idOf(el), detail: `"${t.slice(cut + 1)}" sits alone on the last line: tighten the copy or widen the box (text-wrap: balance)` });
}
// A column that spreads a few children apart, leaving an empty band.
for (const el of [frame, ...els]) {
  const cs = win.getComputedStyle(el);
  if (!cs.display.includes('flex') || !cs.flexDirection.startsWith('column') || !['space-between', 'space-around', 'space-evenly'].includes(cs.justifyContent)) continue;
  const kids = [...el.children].filter((k) => win.getComputedStyle(k).position !== 'absolute');
  const r = el.getBoundingClientRect();
  for (let i = 1; i < kids.length; i++) {
    const gap = kids[i].getBoundingClientRect().top - kids[i - 1].getBoundingClientRect().bottom;
    if (gap > 120 && gap > r.height * 0.25) { problems.push({ kind: 'empty-band', id: idOf(el) || idOf(frame), detail: `${Math.round(gap)} px of empty space between children (justify-content: ${cs.justifyContent}); group the content or give it a fixed gap` }); break; }
  }
}
// Buttons: the label sits in the middle, and the button is not stretched far past it (D-213).
const opaque = (c) => { const p = parse(c); return p && p.a > 0.05; };
for (const el of els) {
  const cs = win.getComputedStyle(el);
  const looks = el.tagName === 'BUTTON' || el.getAttribute('role') === 'button' || (el.tagName === 'A' && (opaque(cs.backgroundColor) || parseFloat(cs.borderTopWidth) > 0));
  if (!looks) continue;
  const label = (el.textContent || '').trim();
  if (!label || label.length > 40 || el.querySelector('img,svg,input,select,textarea')) continue;
  const range = d.createRange(); range.selectNodeContents(el);
  const t = range.getBoundingClientRect(), r = el.getBoundingClientRect();
  if (!t.width || !r.width || r.height > 120) continue;
  const dy = (t.top + t.height / 2) - (r.top + r.height / 2);
  const dx = (t.left + t.width / 2) - (r.left + r.width / 2);
  if (Math.abs(dy) > Math.max(3, r.height * 0.12)) problems.push({ kind: 'button-off-centre', id: idOf(el), detail: `"${label.slice(0, 24)}" sits ${Math.round(Math.abs(dy))} px ${dy > 0 ? 'low' : 'high'} in its ${Math.round(r.height)} px button: display: inline-flex; align-items: center; equal block padding; line-height 1` });
  else if (Math.abs(dx) > Math.max(6, r.width * 0.12) && cs.textAlign !== 'left' && cs.textAlign !== 'start') problems.push({ kind: 'button-off-centre', id: idOf(el), detail: `"${label.slice(0, 24)}" is ${Math.round(Math.abs(dx))} px off the middle of its button: justify-content: center; equal inline padding` });
  const parent = el.parentElement ? el.parentElement.getBoundingClientRect() : r;
  if (r.height <= 64 && r.width > Math.max(t.width * 3, t.width + 200) && r.width < parent.width * 0.9) problems.push({ kind: 'button-stretched', id: idOf(el), detail: `a ${Math.round(r.width)} px button for a ${Math.round(t.width)} px label: size it to the label (padding 12–24 px each side), or make it the full width of its column on purpose` });
}
const top = (m, n) => Object.entries(m).sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, v]) => `${k} ×${v}`);
return { size: `${Math.round(fr.width)}×${Math.round(fr.height)}`, layers: els.length, problems: problems.slice(0, 60), design: { fonts: top(fonts, 6), textStyles: top(sizes, 10), textColors: top(colors, 8), fills: top(fills, 8), radii: top(radii, 6) } };
"#;

/// `png` with its long side at most `edge`.
pub fn shrink(png: &[u8], edge: f64) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(png).map_err(|e| e.to_string())?;
    if img.width().max(img.height()) as f64 <= edge {
        return Ok(png.to_vec());
    }
    let mut out = std::io::Cursor::new(Vec::new());
    img.resize(edge as u32, edge as u32, image::imageops::FilterType::Triangle).write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// A picture on white, as a browser shows a page with no ground of its own. The preview window
/// captures such a page see-through.
pub fn on_white(png: &[u8]) -> Result<Vec<u8>, String> {
    let mut img = image::load_from_memory(png).map_err(|e| e.to_string())?.to_rgba8();
    if img.pixels().all(|p| p[3] == 255) {
        return Ok(png.to_vec());
    }
    for p in img.pixels_mut() {
        let a = p[3] as u32;
        for c in 0..3 {
            p[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
        }
        p[3] = 255;
    }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Crops PNG bytes to a box in CSS pixels at `scale`.
pub fn crop(png: &[u8], x: f64, y: f64, w: f64, h: f64, scale: f64) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let x0 = (x * scale).floor().clamp(0.0, iw - 1.0);
    let y0 = (y * scale).floor().clamp(0.0, ih - 1.0);
    let x1 = ((x + w) * scale).ceil().clamp(x0 + 1.0, iw);
    let y1 = ((y + h) * scale).ceil().clamp(y0 + 1.0, ih);
    let out = img.crop_imm(x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32);
    let mut buf = std::io::Cursor::new(Vec::new());
    out.write_to(&mut buf, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(buf.into_inner())
}
