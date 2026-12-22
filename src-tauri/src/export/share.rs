// SPDX-License-Identifier: AGPL-3.0-only
//! Share as one HTML file (step 13, Design Studio's Download, D-145, D-173): a page or the whole
//! project in a single file that opens offline in any browser. Frames keep their states and
//! prototype links: the overview shows every frame; opening one shows it at its size, its states
//! switch from pills, and clicking a linked layer goes to its target, as the in-app player does.
//!
//! The designs sit in sandboxed iframes without scripts, so a shared file runs no design code.
//! Fonts and tokens are written once and each frame's document is put together when shown.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::documents::Workspace;
use crate::mcp::{assets, frame};

/// The shared file for `frames` on `page` (every frame when empty), or every page's frames.
pub fn build(app: &AppHandle, project: &str, page: &str, frames: &[String], whole: bool) -> Result<String, String> {
    let ws = app.state::<Arc<Workspace>>();
    let (title, tokens, dir, pages) = ws.with(project, |p| {
        let all_tokens = p.tokens();
        // An agent's draft is not part of the project until it is applied (D-247).
        let drafts: Vec<String> = p.drafts().into_iter().map(|d| d.page).collect();
        let infos: Vec<_> = p.pages().into_iter().filter(|i| i.id == page || !drafts.contains(&i.id)).collect();
        let chosen: Vec<_> = if whole { infos } else { infos.into_iter().filter(|i| i.id == page).collect() };
        let mut pages = Vec::new();
        for info in chosen {
            let pg = p.page(&info.id)?;
            let ids: Vec<String> = if !whole && !frames.is_empty() { frames.to_vec() } else { pg.frames() };
            let mut list = Vec::new();
            for id in ids {
                let Some(n) = pg.node(&id) else { continue };
                let Some(b) = n.frame else { continue };
                let sub = pg.subtree(&id);
                let links: Vec<(String, Vec<(String, String)>)> = sub.iter().filter_map(|x| pg.node(x).map(|n| (x.clone(), n.link))).collect();
                let mut css = beryl_core::motion::responsive_css(links.iter().map(|(x, l)| (x.as_str(), l.as_slice())));
                for x in &sub {
                    if let Some(m) = pg.node(x).filter(|n| !n.mat.is_empty()) {
                        let r = beryl_core::material::resolve(&m.mat, &all_tokens);
                        css.push_str(&beryl_core::material::export_css(&format!("[data-b-id=\"{x}\"]"), &r));
                    }
                }
                let body = pg.html(&id, beryl_core::html::SerializeOpts { meta: true });
                list.push((id, n.name.unwrap_or_else(|| "Frame".into()), b, css, body));
            }
            pages.push((info.name, list));
        }
        Ok((p.info().name, p.design_css(), PathBuf::from(p.info().path), pages))
    })?;
    let mut text = tokens.clone();
    let mut out_pages = Vec::new();
    let mut count = 0;
    for (name, list) in pages {
        let mut fr = Vec::new();
        for (id, fname, b, css, body) in list {
            let body = assets::resolve_beryl_assets(&dir, &body);
            text.push_str(&body);
            count += 1;
            fr.push(json!({ "id": id, "name": fname, "x": b.x, "y": b.y, "w": b.w, "h": b.h, "css": css, "body": body }));
        }
        out_pages.push(json!({ "name": name, "frames": fr }));
    }
    if count == 0 {
        return Err("there are no frames to share".into());
    }
    let faces = frame::font_faces_inline(app, &dir, &text);
    let data = json!({ "title": title, "faces": faces, "tokens": tokens, "base": frame::base_css(app), "pages": out_pages });
    Ok(page_html(&title, &data))
}

fn page_html(title: &str, data: &Value) -> String {
    // `</` inside the JSON would end the script element early.
    let payload = data.to_string().replace("</", "<\\/").replace("<!--", "<\\!--");
    let t = title.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"generator\" content=\"Beryl\">\n<title>{t}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<header class=\"bar\"><div class=\"who\"><span class=\"mark\" aria-hidden=\"true\"></span><h1 id=\"title\"></h1></div><nav id=\"pages\" aria-label=\"Pages\"></nav><div class=\"view-tools\" id=\"tools\" hidden><button id=\"back\" type=\"button\">All frames</button><span id=\"crumb\"></span><div id=\"states\" class=\"states\" role=\"group\" aria-label=\"States\"></div><span class=\"grow\"></span><button id=\"prev\" type=\"button\" aria-label=\"Previous frame\">&#8592;</button><button id=\"next\" type=\"button\" aria-label=\"Next frame\">&#8594;</button></div></header>\n<main id=\"main\"></main>\n<script type=\"application/json\" id=\"beryl-data\">{payload}</script>\n<script>{SCRIPT}</script>\n</body>\n</html>\n"
    )
}

const STYLE: &str = r#"
:root{color-scheme:light dark;--bg:#f0f1f3;--surface:#fff;--ink:#111315;--ink2:#5b6168;--ink3:#8a9097;--line:#e1e4e8;--accent:#2068cb;--r:14px;font:13px/18px ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;-webkit-font-smoothing:antialiased}
@media (prefers-color-scheme:dark){:root{--bg:#111213;--surface:#18191b;--ink:#ecedef;--ink2:#a4a8ae;--ink3:#767b82;--line:rgba(255,255,255,.1);--accent:#58a2f2}}
*{box-sizing:border-box}html,body{margin:0;background:var(--bg);color:var(--ink)}
.bar{position:sticky;top:0;z-index:5;display:flex;align-items:center;gap:16px;min-height:52px;padding:8px 20px;background:color-mix(in srgb,var(--bg) 88%,transparent);backdrop-filter:blur(12px);border-bottom:1px solid var(--line);flex-wrap:wrap}
.who{display:flex;align-items:center;gap:10px;min-width:0}.mark{width:14px;height:14px;border-radius:4px;background:var(--ink);flex:none}
h1{margin:0;font-size:13px;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:40vw}
nav{display:flex;gap:2px}nav button,.view-tools button,.states button{font:inherit;color:var(--ink2);background:none;border:0;border-radius:8px;height:28px;padding:0 10px;cursor:pointer}
nav button:hover,.view-tools button:hover,.states button:hover{background:color-mix(in srgb,var(--ink) 6%,transparent);color:var(--ink)}
nav button[aria-current=true],.states button[aria-pressed=true]{background:var(--surface);color:var(--ink);box-shadow:0 0 0 1px var(--line)}
button:focus-visible{outline:2px solid var(--accent);outline-offset:1px}
.view-tools{display:flex;align-items:center;gap:6px;flex:1;min-width:0}.view-tools[hidden]{display:none}.grow{flex:1}
#crumb{color:var(--ink);font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.states{display:flex;gap:2px;padding-left:6px;margin-left:4px;border-left:1px solid var(--line)}.states:empty{display:none}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(260px,1fr));gap:28px 20px;padding:28px 20px 60px;max-width:1600px;margin:0 auto}
.card{all:unset;display:flex;flex-direction:column;gap:10px;cursor:pointer;border-radius:var(--r)}
.card:focus-visible{outline:2px solid var(--accent);outline-offset:4px}
.thumb{position:relative;aspect-ratio:4/3;border-radius:12px;background:var(--surface);box-shadow:0 0 0 1px var(--line);overflow:hidden;display:flex;align-items:flex-start;justify-content:center}
.card:hover .thumb{box-shadow:0 0 0 1px var(--line),0 8px 24px rgba(0,0,0,.08)}
.thumb iframe{border:0;transform-origin:top center;pointer-events:none;flex:none;background:#fff}
.meta{display:flex;justify-content:space-between;gap:8px;padding:0 2px}.meta b{font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.meta span{color:var(--ink3);font:12px/16px ui-monospace,"Cascadia Mono",monospace;white-space:nowrap}
.stage{display:flex;justify-content:center;padding:28px 20px 60px}
.stage iframe{border:0;background:#fff;border-radius:4px;box-shadow:0 0 0 1px var(--line),0 12px 32px rgba(0,0,0,.08);transform-origin:top center}
.empty{padding:80px 20px;text-align:center;color:var(--ink2)}
@media (prefers-reduced-motion:no-preference){.stage iframe{animation:in .18s cubic-bezier(.22,1,.36,1)}@keyframes in{from{opacity:0;transform:translateY(4px) scale(var(--s,1))}}}
"#;

const SCRIPT: &str = r#"
(() => {
  const data = JSON.parse(document.getElementById('beryl-data').textContent)
  const $ = (id) => document.getElementById(id)
  const main = $('main')
  const CSP = "default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:"
  const docOf = (f) => `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${CSP}"><style>${data.faces}${data.tokens}${f.css}${data.base}html,body{margin:0}body>*:first-child{position:relative;box-sizing:border-box;min-height:100%;overflow:hidden;container-type:inline-size}[data-b-go]{cursor:pointer}</style></head><body>${f.body}</body></html>`
  const all = data.pages.flatMap((p, pi) => p.frames.map((f) => ({ ...f, page: pi })))
  let page = 0
  let history = []
  $('title').textContent = data.title
  const pages = $('pages')
  if (data.pages.length > 1) data.pages.forEach((p, i) => {
    const b = document.createElement('button')
    b.type = 'button'
    b.textContent = p.name
    b.onclick = () => { page = i; location.hash = '' ; overview() }
    pages.append(b)
  })
  function frameEl(f, maxW) {
    const i = document.createElement('iframe')
    i.setAttribute('sandbox', 'allow-same-origin')
    i.title = f.name
    i.width = f.w
    i.height = f.h
    i.srcdoc = docOf(f)
    const s = Math.min(1, maxW / f.w)
    i.style.setProperty('--s', s)
    i.style.transform = `scale(${s})`
    return { el: i, s }
  }
  function overview() {
    $('tools').hidden = true
    pages.hidden = false
    ;[...pages.children].forEach((b, i) => b.setAttribute('aria-current', String(i === page)))
    main.replaceChildren()
    const list = data.pages[page]?.frames ?? []
    if (!list.length) { main.innerHTML = '<p class="empty">This page has no frames.</p>'; return }
    const grid = document.createElement('div')
    grid.className = 'grid'
    for (const f of list) {
      const card = document.createElement('button')
      card.className = 'card'
      card.type = 'button'
      const thumb = document.createElement('div')
      thumb.className = 'thumb'
      const meta = document.createElement('div')
      meta.className = 'meta'
      const b = document.createElement('b'); b.textContent = f.name
      const sz = document.createElement('span'); sz.textContent = `${Math.round(f.w)}×${Math.round(f.h)}`
      meta.append(b, sz)
      card.append(thumb, meta)
      card.onclick = () => open(f.id, true)
      grid.append(card)
      // Thumbnails load as they scroll into view.
      new IntersectionObserver((es, o) => {
        if (!es[0].isIntersecting) return
        o.disconnect()
        const w = thumb.clientWidth
        const { el, s } = frameEl(f, w)
        el.loading = 'lazy'
        el.tabIndex = -1
        thumb.style.aspectRatio = `${w} / ${Math.min(f.h * s, w * 1.25)}`
        thumb.append(el)
      }, { rootMargin: '400px' }).observe(thumb)
    }
    main.append(grid)
  }
  function states(doc) {
    const root = doc.body.firstElementChild
    const box = $('states')
    box.replaceChildren()
    const kids = root ? [...root.children].filter((c) => c.hasAttribute('data-b-screen-state')) : []
    if (kids.length < 2) return
    for (const k of kids) {
      const b = document.createElement('button')
      b.type = 'button'
      const name = k.getAttribute('data-b-screen-state')
      b.textContent = name.charAt(0).toUpperCase() + name.slice(1)
      b.setAttribute('aria-pressed', String(!k.hasAttribute('data-b-hidden')))
      b.onclick = () => {
        for (const o of kids) o.toggleAttribute('data-b-hidden', o !== k)
        ;[...box.children].forEach((x) => x.setAttribute('aria-pressed', String(x === b)))
      }
      box.append(b)
    }
  }
  function open(id, push) {
    const f = all.find((x) => x.id === id)
    if (!f) return
    if (push && location.hash.slice(1) !== id) history.push(location.hash.slice(1))
    if (location.hash.slice(1) !== id) location.hash = id
    page = f.page
    $('tools').hidden = false
    pages.hidden = true
    $('crumb').textContent = f.name
    main.replaceChildren()
    const stage = document.createElement('div')
    stage.className = 'stage'
    const { el, s } = frameEl(f, Math.max(320, innerWidth - 40))
    stage.style.height = `${f.h * s + 88}px`
    el.onload = () => {
      const doc = el.contentDocument
      if (!doc) return
      states(doc)
      doc.addEventListener('click', (e) => {
        const t = e.target.closest?.('[data-b-go]')
        if (!t) return
        e.preventDefault()
        const to = t.getAttribute('data-b-go')
        if (to === 'back') back()
        else open(to, true)
      })
    }
    stage.append(el)
    main.append(stage)
    scrollTo({ top: 0 })
  }
  function back() {
    const prev = history.pop()
    if (prev) open(prev, false)
    else { location.hash = ''; overview() }
  }
  function step(d) {
    const cur = all.findIndex((x) => x.id === location.hash.slice(1))
    const list = all.filter((x) => x.page === (all[cur]?.page ?? page))
    const i = list.findIndex((x) => x.id === location.hash.slice(1))
    const n = list[(i + d + list.length) % list.length]
    if (n) open(n.id, false)
  }
  $('back').onclick = () => { history = []; location.hash = ''; overview() }
  $('prev').onclick = () => step(-1)
  $('next').onclick = () => step(1)
  addEventListener('keydown', (e) => {
    if ($('tools').hidden) return
    if (e.key === 'Escape') { history = []; location.hash = ''; overview() }
    if (e.key === 'ArrowRight') step(1)
    if (e.key === 'ArrowLeft') step(-1)
  })
  addEventListener('hashchange', () => {
    const id = location.hash.slice(1)
    if (!id) { if (!$('tools').hidden) overview() } else if ($('crumb').textContent !== all.find((x) => x.id === id)?.name) open(id, false)
  })
  if (location.hash.length > 1) open(location.hash.slice(1), false)
  else overview()
})()
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_cannot_end_its_script() {
        let html = page_html("A <b> & co", &json!({"pages": [], "x": "</script><script>alert(1)</script>"}));
        assert_eq!(html.matches("</script>").count(), 2, "{html}");
        assert!(html.contains("<title>A &lt;b> &amp; co</title>"));
    }
}
