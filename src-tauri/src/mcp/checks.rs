// SPDX-License-Identifier: AGPL-3.0-only
//! Agents check their own work (D-260): many frames in one call, one frame under stress, and a
//! prototype clicked through. All of it runs on copies in the hidden render windows; nothing on
//! the canvas changes, so it costs the user no undo step.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Value, json};

use super::frame;
use super::tools::{Ctx, Out, inspect, list, num, opt};

/// Problems listed per frame when many are checked; the rest are counted.
const PER_FRAME: usize = 8;
/// The long side of the pictures these checks return.
const PICTURE_EDGE: f64 = 900.0;

fn count_kinds<'a>(problems: impl Iterator<Item = &'a Value>) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for p in problems {
        *m.entry(p["kind"].as_str().unwrap_or("other").to_owned()).or_insert(0) += 1;
    }
    m
}

/// One frame's line in a check of many, or none when it has nothing to fix.
fn frame_report(id: &str, name: &str, problems: &[Value]) -> Option<Value> {
    if problems.is_empty() {
        return None;
    }
    let mut v = json!({"id": id, "name": name, "problems": problems.iter().take(PER_FRAME).collect::<Vec<_>>()});
    if problems.len() > PER_FRAME {
        v["more"] = json!(count_kinds(problems[PER_FRAME..].iter()));
    }
    Some(v)
}

/// Checks several frames, as many at once as there are render windows, and returns only those
/// with problems.
pub async fn many(ctx: &Ctx, project: &str, page: &str, frames: Vec<String>) -> Result<Value, String> {
    let names = names(ctx, project, page, &frames)?;
    let total = frames.len();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let worker = || async {
        let mut out = Vec::new();
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(f) = frames.get(i) else { return out };
            out.push((i, inspect(ctx, project, page, f).await));
        }
    };
    let (a, b, c) = tokio::join!(worker(), worker(), worker());
    let mut results: Vec<_> = a.into_iter().chain(b).chain(c).collect();
    results.sort_by_key(|(i, _)| *i);
    let (mut bad, mut failed, mut all) = (Vec::new(), Vec::new(), Vec::new());
    for (i, r) in results {
        let id = &frames[i];
        let name = names.get(id).map(String::as_str).unwrap_or("Frame");
        match r {
            Ok(v) => {
                let problems = v["problems"].as_array().cloned().unwrap_or_default();
                bad.extend(frame_report(id, name, &problems));
                all.extend(problems);
            }
            Err(e) => failed.push(json!({"id": id, "name": name, "error": e})),
        }
    }
    let mut out = json!({"checked": total, "clean": total - bad.len() - failed.len(), "frames": bad});
    if !all.is_empty() {
        out["totals"] = json!(count_kinds(all.iter()));
    }
    if !failed.is_empty() {
        out["failed"] = json!(failed);
    }
    Ok(out)
}

fn names(ctx: &Ctx, project: &str, page: &str, frames: &[String]) -> Result<HashMap<String, String>, String> {
    ctx.ws().with(project, |p| {
        let pg = p.page(page)?;
        Ok(frames.iter().filter_map(|f| Some((f.clone(), pg.node(f)?.name.unwrap_or_else(|| "Frame".into())))).collect())
    })
}

// ---------- stress ----------

/// One way of showing a frame. Unset parts stay as the frame has them.
#[derive(Debug, Clone, Default, PartialEq)]
struct Variant {
    width: Option<u32>,
    theme: Option<String>,
    state: Option<String>,
    long: bool,
}

impl Variant {
    fn label(&self) -> String {
        let mut parts = Vec::new();
        if let Some(s) = &self.state {
            parts.push(format!("state {s}"));
        }
        if let Some(t) = &self.theme {
            parts.push(format!("theme {t}"));
        }
        if self.long {
            parts.push("long text".into());
        }
        if let Some(w) = self.width {
            parts.push(format!("{w} px wide"));
        }
        parts.join(", ")
    }

    fn arg(&self) -> Value {
        json!({"width": self.width, "theme": self.theme, "state": self.state, "long": self.long})
    }
}

/// A variant that adds problems, and the frame's size in it.
type Broken = (Variant, f64, f64, Vec<Value>);

/// The widths worth trying for a frame this wide. A small piece (a card, an icon) has none.
fn default_widths(w: f64) -> Vec<u32> {
    let all: &[u32] = if w < 280.0 { &[] } else if w <= 520.0 { &[320, 375, 430] } else { &[375, 768, 1024, 1440, 1920] };
    all.iter().copied().filter(|x| (f64::from(*x) - w).abs() > 8.0).collect()
}

/// Each width, theme and state on its own, long text as it is, and long text at the narrowest
/// width: the pairs that break, without every combination.
fn variants(widths: &[u32], themes: &[String], states: &[String], text: bool) -> Vec<Variant> {
    let mut v: Vec<Variant> = widths.iter().map(|w| Variant { width: Some(*w), ..Default::default() }).collect();
    v.extend(themes.iter().map(|t| Variant { theme: Some(t.clone()), ..Default::default() }));
    v.extend(states.iter().map(|s| Variant { state: Some(s.clone()), ..Default::default() }));
    if text {
        v.push(Variant { long: true, ..Default::default() });
        if let Some(w) = widths.iter().min() {
            v.push(Variant { long: true, width: Some(*w), ..Default::default() });
        }
    }
    v
}

/// Keeps how the frame was, and gives `__stress.apply(variant)`.
const STRESS_SETUP: &str = r#"
const frame = d.body.firstElementChild;
if (!frame) return { error: 'the frame is empty' };
const host = d.defaultView.frameElement;
const was = { width: host.style.width, theme: frame.getAttribute('data-b-theme') };
const states = [...frame.children].filter((e) => e.hasAttribute('data-b-screen-state')).map((el) => ({ el, name: el.getAttribute('data-b-screen-state'), hidden: el.hasAttribute('data-b-hidden') }));
const texts = [];
const walk = d.createTreeWalker(frame, 4);
for (let n = walk.nextNode(); n; n = walk.nextNode()) { if (n.textContent.trim() && !n.parentElement.closest('style,script')) texts.push([n, n.textContent]); }
// Text as a real product meets it: longer translations, long names, large numbers.
const longer = (t) => {
  const s = t.trim();
  if (/^[^\p{L}]*\d[^\p{L}]*$/u.test(s)) return /^\d{1,2}$/.test(s) ? '128' : s.replace(/\d[\d.,\s]*/, (m) => (m.replace(/\D/g, '').length > 6 ? m : '1,284,930' + (/[.,]\d{2}\s*$/.test(m) ? '.50' : '')));
  if (!/\p{L}/u.test(s)) return t;
  const words = s.split(/\s+/);
  const times = s.length <= 12 ? 2.5 : s.length <= 40 ? 2 : 1.5;
  let out = s;
  for (let i = 0; out.length < s.length * times; i++) out += ' ' + words[i % words.length].toLowerCase();
  return out;
};
const show = (el, on) => (on ? el.removeAttribute('data-b-hidden') : el.setAttribute('data-b-hidden', ''));
window.__stress = {
  apply(v) {
    host.style.width = v.width ? `${v.width}px` : was.width;
    const theme = v.theme ? (v.theme === 'light' ? null : v.theme) : was.theme;
    if (theme) frame.setAttribute('data-b-theme', theme); else frame.removeAttribute('data-b-theme');
    for (const s of states) show(s.el, v.state ? s.name === v.state : !s.hidden);
    for (const [n, t] of texts) n.textContent = v.long ? longer(t) : t;
    const r = frame.getBoundingClientRect();
    return { w: Math.round(r.width), h: Math.round(r.height) };
  },
  lines() {
    const out = {};
    for (const el of frame.querySelectorAll('button,[role="button"],[role="tab"],a')) {
      const id = el.closest('[data-b-id]')?.getAttribute('data-b-id');
      const s = el.textContent.trim();
      if (!id || !s || s.length > 160) continue;
      const g = d.createRange(); g.selectNodeContents(el);
      const lh = parseFloat(d.defaultView.getComputedStyle(el).lineHeight) || parseFloat(d.defaultView.getComputedStyle(el).fontSize) * 1.4;
      out[id] = Math.round(g.getBoundingClientRect().height / lh);
    }
    return out;
  },
  // Words lost behind the edge of a box around them (inspect sees a layer's own text only).
  cut() {
    const win = d.defaultView, out = [];
    for (const [n] of texts) {
      const id = n.parentElement.closest('[data-b-id]')?.getAttribute('data-b-id');
      if (!id || out.some((o) => o.id === id)) continue;
      const g = d.createRange(); g.selectNodeContents(n);
      const r = g.getBoundingClientRect();
      if (!r.width || !r.height) continue;
      for (let e = n.parentElement; e && e !== frame; e = e.parentElement) {
        const c = win.getComputedStyle(e);
        if (c.overflowX === 'visible' && c.overflowY === 'visible') continue;
        // A list that scrolls, an ellipsis and a line clamp cut on purpose.
        if (/auto|scroll/.test(c.overflowX + c.overflowY) || c.textOverflow === 'ellipsis' || (c.webkitLineClamp && c.webkitLineClamp !== 'none')) break;
        const b = e.getBoundingClientRect();
        const x = Math.round(Math.max(r.right - b.right, b.left - r.left)), y = Math.round(Math.max(r.bottom - b.bottom, b.top - r.top));
        if (x > 2 || y > Math.min(6, r.height / 3)) { out.push({ kind: 'clipped-text', id, detail: `text is cut off by the box around it (${Math.max(x, y)} px lost)` }); break; }
      }
    }
    return out;
  },
};
return { states: states.map((s) => s.name), shown: states.find((s) => !s.hidden)?.name ?? null, theme: was.theme };
"#;

/// The kinds of problem a variant can cause; the others were there before or are noise in it.
fn relevant(v: &Variant, kind: &str) -> bool {
    let layout = matches!(kind, "overflow" | "clipped-text" | "overlap" | "button-wraps" | "image-distorted" | "svg-distorted" | "svg-squished");
    v.state.is_some() || (v.theme.is_some() && kind == "low-contrast") || ((v.width.is_some() || v.long) && layout)
}

fn key(p: &Value) -> (String, String) {
    (p["kind"].as_str().unwrap_or_default().to_owned(), p["id"].as_str().unwrap_or_default().to_owned())
}

/// Buttons whose label takes more lines than it did.
fn wrapped(before: &Value, now: &Value) -> Vec<Value> {
    let Some(now) = now.as_object() else { return vec![] };
    now.iter()
        .filter_map(|(id, n)| {
            let (n, b) = (n.as_i64()?, before[id].as_i64()?);
            (b == 1 && n > 1).then(|| json!({"kind": "button-wraps", "id": id, "detail": format!("its label breaks over {n} lines")}))
        })
        .collect()
}

async fn cut(loaded: &crate::render::Loaded) -> Result<Vec<Value>, String> {
    let v = frame::eval(loaded, "return window.__stress.cut();", &Value::Null).await?;
    Ok(v.as_array().cloned().unwrap_or_default())
}

/// Shows one frame at other widths, in every theme and state, and with long text, and returns the
/// problems each of them adds, with pictures of the worst.
pub async fn stress(ctx: &Ctx, project: &str, page: &str, f: &str, a: &Value) -> Result<Out, String> {
    let (themes, shown_name) = ctx.ws().with(project, |p| {
        let tokens = p.tokens();
        let mut t: Vec<String> = Vec::new();
        if tokens.iter().any(|t| t.dark.is_some()) {
            t.extend(["light".to_owned(), "dark".to_owned()]);
        }
        t.extend(p.modes().into_iter().map(|m| m.id).filter(|m| tokens.iter().any(|t| t.modes.contains_key(m))));
        let name = p.page(page)?.node(f).and_then(|n| n.name).unwrap_or_else(|| "Frame".into());
        Ok((t, name))
    })?;
    let (loaded, doc) = frame::load(&ctx.app, project, page, f, 1.0).await?;
    let setup = frame::eval(&loaded, STRESS_SETUP, &Value::Null).await?;
    if let Some(e) = setup["error"].as_str() {
        return Err(e.to_owned());
    }
    let here = setup["theme"].as_str().unwrap_or("light").to_owned();
    let states: Vec<String> = setup["states"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_owned)).filter(|s| setup["shown"].as_str() != Some(s)).collect();
    let pick = |k: &str, all: Vec<String>| if a.get(k).is_some_and(|v| !v.is_null()) { list(a, k) } else { all };
    let widths: Vec<u32> = match a.get("widths").and_then(Value::as_array) {
        Some(w) => w.iter().filter_map(Value::as_f64).filter(|w| (120.0..=3840.0).contains(w)).map(|w| w.round() as u32).take(8).collect(),
        None => default_widths(doc.w),
    };
    let themes = pick("themes", themes.into_iter().filter(|t| *t != here).collect());
    let states = pick("states", states);
    let text = a.get("text").and_then(Value::as_bool).unwrap_or(true);
    let all = variants(&widths, &themes, &states, text);
    if all.is_empty() {
        return Err("nothing to try: pass widths, or give the frame states or its tokens dark values".into());
    }

    let base = frame::eval(&loaded, frame::INSPECT, &Value::Null).await?;
    let base_lines = frame::eval(&loaded, "return window.__stress.lines();", &Value::Null).await?;
    let mut base: Vec<Value> = base["problems"].as_array().cloned().unwrap_or_default();
    base.extend(cut(&loaded).await?);
    let known: BTreeSet<(String, String)> = base.iter().map(key).collect();
    let mut fine: Vec<String> = vec![];
    let mut broken: Vec<Broken> = vec![];
    for v in all {
        let size = frame::eval(&loaded, "return window.__stress.apply(arg);", &v.arg()).await?;
        loaded.painted().await?;
        let found = frame::eval(&loaded, frame::INSPECT, &Value::Null).await?;
        let lines = frame::eval(&loaded, "return window.__stress.lines();", &Value::Null).await?;
        let mut problems: Vec<Value> = found["problems"].as_array().cloned().unwrap_or_default();
        for c in cut(&loaded).await? {
            if !problems.iter().any(|p| key(p) == key(&c)) {
                problems.push(c);
            }
        }
        problems.extend(wrapped(&base_lines, &lines));
        problems.retain(|p| relevant(&v, p["kind"].as_str().unwrap_or_default()) && !known.contains(&key(p)));
        if problems.is_empty() {
            fine.push(v.label());
        } else {
            broken.push((v, size["w"].as_f64().unwrap_or(doc.w), size["h"].as_f64().unwrap_or(doc.h), problems));
        }
    }

    // Pictures of the worst, so the agent sees how it breaks.
    let shots = num(a, "pictures").unwrap_or(2.0).clamp(0.0, 4.0) as usize;
    let mut order: Vec<usize> = (0..broken.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(broken[*i].3.len()));
    let (mut pngs, mut pictured) = (vec![], vec![]);
    for i in order.into_iter().take(shots) {
        let (v, _, _, _) = &broken[i];
        let size = frame::eval(&loaded, "return window.__stress.apply(arg);", &v.arg()).await?;
        let (w, h) = (size["w"].as_f64().unwrap_or(doc.w), size["h"].as_f64().unwrap_or(doc.h).clamp(1.0, 2400.0));
        loaded.rescale(w, h, 1.0).await?;
        pngs.push(loaded.capture_clip(0.0, 0.0, w, h, (PICTURE_EDGE / w.max(h)).min(1.0)).await?);
        pictured.push(v.label());
    }
    let mut out = json!({
        "frame": f,
        "name": shown_name,
        "tried": fine.len() + broken.len(),
        "fine": fine,
        "breaks": broken.iter().map(|(v, w, h, p)| {
            let mut b = json!({"when": v.label(), "size": format!("{w}×{h}"), "problems": p.iter().take(PER_FRAME).collect::<Vec<_>>()});
            if p.len() > PER_FRAME {
                b["more"] = json!(count_kinds(p[PER_FRAME..].iter()));
            }
            b
        }).collect::<Vec<_>>(),
    });
    if !known.is_empty() {
        out["alreadyThere"] = json!(format!("{} without any stress: inspect_frame lists them", plural(known.len(), "problem")));
    }
    if pngs.is_empty() {
        return Ok(Out::Json(out));
    }
    out["pictures"] = json!(pictured);
    Ok(Out::Images { pngs, note: out.to_string() })
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

// ---------- prototypes ----------

/// A frame and the links in it: `(layer, target)`, where the target is a frame id or `back`.
#[derive(Debug, Clone)]
struct Screen {
    id: String,
    name: String,
    links: Vec<(String, String)>,
}

/// What the links alone say: broken ones, screens nobody can reach, and screens with no way on.
fn flow(screens: &[Screen], start: &str) -> Value {
    let by: HashMap<&str, &Screen> = screens.iter().map(|s| (s.id.as_str(), s)).collect();
    let name = |id: &str| by.get(id).map_or_else(|| id.to_owned(), |s| s.name.clone());
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    let mut queue = vec![start];
    while let Some(id) = queue.pop() {
        if !reached.insert(id) {
            continue;
        }
        if let Some(s) = by.get(id) {
            queue.extend(s.links.iter().map(|(_, to)| to.as_str()).filter(|to| by.contains_key(to)));
        }
    }
    let broken: Vec<Value> = screens
        .iter()
        .flat_map(|s| s.links.iter().filter(|(_, to)| to != "back" && !by.contains_key(to.as_str())).map(move |(l, _)| json!({"frame": s.id, "name": s.name, "id": l, "detail": "goes to a frame that is not on this page"})))
        .collect();
    // Only screens that belong to a prototype: ones with links of their own.
    let unreached: Vec<Value> = screens.iter().filter(|s| !s.links.is_empty() && !reached.contains(s.id.as_str())).map(|s| json!({"frame": s.id, "name": s.name})).collect();
    let dead: Vec<Value> = reached.iter().filter_map(|id| by.get(id)).filter(|s| s.links.is_empty()).map(|s| json!({"frame": s.id, "name": s.name})).collect();
    let map: Vec<String> = screens
        .iter()
        .filter(|s| reached.contains(s.id.as_str()) && !s.links.is_empty())
        .map(|s| {
            let mut to: Vec<String> = s.links.iter().map(|(_, t)| if t == "back" { "back".into() } else { name(t) }).collect();
            to.dedup();
            format!("{} → {}", s.name, to.join(", "))
        })
        .collect();
    json!({"start": name(start), "reached": reached.len(), "map": map, "brokenLinks": broken, "notReached": unreached, "deadEnds": dead})
}

/// Links a person could not click, and things that look clickable but do nothing.
const LINKS: &str = r#"
const frame = d.body.firstElementChild;
if (!frame) return { blocked: [], silent: [] };
const win = d.defaultView, idOf = (e) => e?.closest('[data-b-id]')?.getAttribute('data-b-id');
const say = (e) => (e.innerText || e.getAttribute('aria-label') || e.getAttribute('data-b-name') || e.tagName).trim().replace(/\s+/g, ' ').slice(0, 40);
const seen = (e) => { const c = win.getComputedStyle(e), r = e.getBoundingClientRect(); return c.visibility !== 'hidden' && (c.display === 'contents' || (r.width > 0 && r.height > 0)); };
const blocked = [], silent = [];
for (const e of frame.querySelectorAll('[data-b-go]')) {
  if (e.closest('[data-b-hidden]')) continue;
  const id = idOf(e);
  if (!seen(e)) { blocked.push({ id, detail: 'has no size, so nobody can click it' }); continue; }
  e.scrollIntoView({ block: 'center', inline: 'center' });
  const r = e.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
  const hit = d.elementFromPoint(x, y);
  if (!hit) blocked.push({ id, text: say(e), detail: 'sits outside the frame' });
  else if (hit !== e && !e.contains(hit) && hit.closest('[data-b-go]')?.getAttribute('data-b-go') !== e.getAttribute('data-b-go')) blocked.push({ id, text: say(e), detail: `is covered by ${idOf(hit)}` });
  else if (Math.min(r.width, r.height) < 24) blocked.push({ id, text: say(e), detail: `is only ${Math.round(r.width)}×${Math.round(r.height)} px to click` });
}
for (const e of frame.querySelectorAll('button,a,[role="button"],[role="link"],[role="tab"]')) {
  if (!seen(e) || e.closest('[data-b-hidden],[data-b-go],[data-b-behaviour]') || e.querySelector('[data-b-go]') || e.hasAttribute('disabled')) continue;
  silent.push(`${idOf(e)} "${say(e)}"`);
}
d.documentElement.scrollTop = 0;
return { blocked, silent: silent.slice(0, 8), silentCount: silent.length };
"#;

/// Does one step in the loaded screen: `{click}`, `{type, into}` or `{state}`.
const STEP: &str = r#"
const frame = d.body.firstElementChild, win = d.defaultView;
const idOf = (e) => e?.closest('[data-b-id]')?.getAttribute('data-b-id');
const seen = (e) => { const r = e.getBoundingClientRect(); return !e.closest('[data-b-hidden]') && win.getComputedStyle(e).visibility !== 'hidden' && r.width > 0 && r.height > 0; };
const norm = (s) => (s || '').trim().replace(/\s+/g, ' ').toLowerCase();
const labelOf = (e) => {
  const own = e.id ? frame.querySelector(`label[for="${win.CSS.escape(e.id)}"]`) : null;
  return [e.getAttribute('aria-label'), e.getAttribute('placeholder'), own?.textContent, e.closest('label')?.textContent, e.tagName === 'INPUT' ? '' : e.innerText, e.getAttribute('data-b-name'), e.getAttribute('name')].map(norm).filter(Boolean);
};
const find = (q, all) => {
  const byId = d.querySelector(`[data-b-id="${win.CSS.escape(q)}"]`);
  if (byId) return byId;
  const want = norm(q), list = all.filter(seen);
  const size = (e) => { const r = e.getBoundingClientRect(); return r.width * r.height; };
  const best = (l) => l.sort((x, y) => size(x) - size(y))[0];
  return best(list.filter((e) => labelOf(e).includes(want))) ?? best(list.filter((e) => labelOf(e).some((t) => t.includes(want))));
};
const texts = (l) => [...new Set(l.filter(seen).map((e) => labelOf(e)[0]).filter(Boolean).map((t) => t.slice(0, 32)))].slice(0, 12);
if (!window.__acts || window.__acts !== d) { window.__acts = d; ((document) => { __BEHAVIOUR__; })(d); }
if (arg.state !== undefined) {
  const states = [...frame.children].filter((e) => e.hasAttribute('data-b-screen-state'));
  if (!states.some((s) => s.getAttribute('data-b-screen-state') === arg.state)) return { error: `no state "${arg.state}"`, choices: states.map((s) => s.getAttribute('data-b-screen-state')) };
  for (const s of states) s.getAttribute('data-b-screen-state') === arg.state ? s.removeAttribute('data-b-hidden') : s.setAttribute('data-b-hidden', '');
  return { did: `showed the state ${arg.state}` };
}
if (arg.type !== undefined) {
  const fields = [...frame.querySelectorAll('input:not([type="checkbox"]):not([type="radio"]):not([type="button"]):not([type="submit"]),textarea,[contenteditable],[role="textbox"],[role="searchbox"]')];
  let e = arg.into ? find(arg.into, fields) ?? find(arg.into, [...frame.querySelectorAll('[data-b-id]')]) : fields.filter(seen)[0];
  if (!e) return { error: arg.into ? `no field "${arg.into}"` : 'no field on this screen', choices: texts(fields) };
  const inner = e.matches('input,textarea') ? e : e.querySelector('input,textarea');
  if (inner) {
    inner.value = arg.type;
    const out = { did: `typed into ${idOf(inner)}`, id: idOf(inner) };
    if (inner.scrollWidth > inner.clientWidth + 1) out.problem = 'the text is longer than the field, so part of it is hidden';
    return out;
  }
  const real = e.matches('[contenteditable],[role="textbox"],[role="searchbox"]');
  e.textContent = arg.type;
  const out = { did: `typed into ${idOf(e)}`, id: idOf(e) };
  const r = e.getBoundingClientRect(), p = (e.parentElement ?? e).getBoundingClientRect();
  if (e.scrollWidth > e.clientWidth + 1 || r.right > p.right + 1) out.problem = 'the text does not fit its field';
  else if (!real) out.problem = 'this is plain text drawn as a field, not an <input>';
  return out;
}
const all = [...frame.querySelectorAll('[data-b-go],button,a,[role],[data-b-behaviour],input,label')];
const e = find(arg.click, all) ?? find(arg.click, [...frame.querySelectorAll('[data-b-id]')]);
if (!e) return { error: `nothing called "${arg.click}" on this screen`, choices: texts(all) };
if (!seen(e)) return { error: `${idOf(e)} is hidden here` };
e.scrollIntoView({ block: 'center', inline: 'center' });
const r = e.getBoundingClientRect(), hit = d.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
if (hit && hit !== e && !e.contains(hit) && !hit.contains(e)) return { error: `${idOf(e)} is covered by ${idOf(hit)}, so the click lands there` };
const target = hit && e.contains(hit) ? hit : e, link = target.closest('[data-b-go]');
if (link) return { did: `clicked ${idOf(e)}`, id: idOf(e), go: link.getAttribute('data-b-go') };
const before = frame.outerHTML;
const box = e.matches('input[type="checkbox"],input[type="radio"]') ? e : e.querySelector('input[type="checkbox"],input[type="radio"]');
const was = box?.checked;
target.dispatchEvent(new win.MouseEvent('click', { bubbles: true, cancelable: true }));
if (frame.outerHTML === before && box?.checked === was) return { did: `clicked ${idOf(e)}`, id: idOf(e), problem: 'nothing happens: it has no link' };
return { did: `clicked ${idOf(e)}, which changed on this screen`, id: idOf(e) };
"#;

fn step_script() -> String {
    STEP.replace("__BEHAVIOUR__", beryl_core::components::BEHAVIOUR_JS)
}

/// Tests the page's prototype: with `steps`, clicks and types through it like a person and
/// returns what happened with a picture of each screen; without, checks every link.
pub async fn prototype(ctx: &Ctx, project: &str, page: &str, a: &Value) -> Result<Out, String> {
    let screens: Vec<Screen> = ctx.ws().with(project, |p| {
        let pg = p.page(page)?;
        Ok(pg
            .frames()
            .into_iter()
            .map(|id| {
                let links = pg
                    .subtree(&id)
                    .into_iter()
                    .filter_map(|l| {
                        let to = pg.node(&l)?.link.into_iter().find(|(k, _)| k == "go")?.1;
                        Some((l, to))
                    })
                    .collect();
                Screen { name: pg.node(&id).and_then(|n| n.name).unwrap_or_else(|| "Frame".into()), id, links }
            })
            .collect())
    })?;
    let start = match opt(a, "start") {
        Some(s) => screens.iter().find(|x| x.id == s || x.name.eq_ignore_ascii_case(&s)).ok_or_else(|| format!("no frame {s} on this page"))?.id.clone(),
        None => first_screen(&screens).ok_or("no layer on this page goes anywhere yet. Set a click with apply_ops: {\"op\": \"set_link\", \"id\": layer, \"link\": {\"go\": frame id or \"back\"}}")?,
    };
    let steps: Vec<Value> = a.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    if steps.is_empty() { links(ctx, project, page, &screens, &start).await } else { walk(ctx, project, page, &screens, &start, &steps, a).await }
}

/// The screen others lead away from: one with links that none leads to, else the first with links.
fn first_screen(screens: &[Screen]) -> Option<String> {
    let led: BTreeSet<&str> = screens.iter().flat_map(|s| s.links.iter().map(|(_, to)| to.as_str())).collect();
    let mut with = screens.iter().filter(|s| !s.links.is_empty());
    let first = with.clone().next()?;
    Some(with.find(|s| !led.contains(s.id.as_str())).unwrap_or(first).id.clone())
}

async fn links(ctx: &Ctx, project: &str, page: &str, screens: &[Screen], start: &str) -> Result<Out, String> {
    let mut out = flow(screens, start);
    let (mut blocked, mut silent) = (vec![], vec![]);
    for s in screens.iter().filter(|s| !s.links.is_empty() || s.id == start) {
        let (loaded, _) = frame::load(&ctx.app, project, page, &s.id, 1.0).await?;
        let r = frame::eval(&loaded, LINKS, &Value::Null).await?;
        for mut b in r["blocked"].as_array().cloned().unwrap_or_default() {
            b["frame"] = json!(s.id);
            blocked.push(b);
        }
        if r["silentCount"].as_u64().unwrap_or(0) > 0 {
            silent.push(json!({"frame": s.id, "name": s.name, "layers": r["silent"], "count": r["silentCount"]}));
        }
    }
    out["hardToClick"] = json!(blocked);
    out["doNothing"] = json!(silent);
    let clean = ["brokenLinks", "notReached", "deadEnds", "hardToClick", "doNothing"].iter().all(|k| out[*k].as_array().is_none_or(Vec::is_empty));
    if let Some(m) = out.as_object_mut() {
        m.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    }
    out["result"] = json!(if clean { "every link works" } else { "see the lists; fix what is not meant" });
    out["next"] = json!("Pass steps to click through it: [{\"click\": \"Sign in\"}, {\"type\": \"a@b.co\", \"into\": \"Email\"}, {\"back\": true}]");
    Ok(Out::Json(out))
}

async fn walk(ctx: &Ctx, project: &str, page: &str, screens: &[Screen], start: &str, steps: &[Value], a: &Value) -> Result<Out, String> {
    let limit = num(a, "pictures").unwrap_or(3.0).clamp(0.0, 6.0) as usize;
    let script = step_script();
    let name = |id: &str| screens.iter().find(|s| s.id == id).map_or("Frame", |s| s.name.as_str()).to_owned();
    let mut here = start.to_owned();
    let mut history: Vec<String> = vec![];
    // What was typed and toggled on each screen, done again when it is opened again.
    let mut kept: HashMap<String, Vec<Value>> = HashMap::new();
    let (mut loaded, mut doc) = frame::load(&ctx.app, project, page, &here, 1.0).await?;
    let (mut log, mut pngs, mut pictured, mut stopped) = (vec![], vec![], vec![], false);
    for (i, step) in steps.iter().take(30).enumerate() {
        let back = step.get("back").is_some_and(|b| b != &Value::Bool(false)) || step.as_str() == Some("back");
        let r = if back {
            json!({"did": "went back", "go": "back"})
        } else if ["click", "type", "state"].iter().any(|k| step.get(*k).is_some_and(Value::is_string)) {
            frame::eval(&loaded, &script, step).await?
        } else {
            json!({"error": "a step is {click}, {type, into}, {state} or {back: true}"})
        };
        let mut line = json!({"step": i + 1, "on": name(&here)});
        for k in ["did", "problem", "error", "choices"] {
            if !r[k].is_null() {
                line[k] = r[k].clone();
            }
        }
        let mut to = None;
        match r["go"].as_str() {
            Some("back") => match history.pop() {
                Some(p) => to = Some(p),
                None => line["problem"] = json!("there is no screen to go back to"),
            },
            Some(id) if screens.iter().any(|s| s.id == id) => {
                history.push(here.clone());
                to = Some(id.to_owned());
            }
            Some(_) => line["error"] = json!("its link goes to a frame that is not on this page"),
            None if r["error"].is_null() => kept.entry(here.clone()).or_default().push(step.clone()),
            None => {}
        }
        let failed = !line["error"].is_null();
        // The screen as it is left, and the last one, show the state the steps made.
        if (to.is_some() || failed || i + 1 == steps.len().min(30)) && pngs.len() < limit {
            loaded.painted().await?;
            pngs.push(picture(&loaded, &doc).await?);
            pictured.push(format!("{} (step {})", name(&here), i + 1));
        }
        if let Some(id) = to {
            line["now"] = json!(name(&id));
            here = id;
            // One render window at a time: let this one go before asking for the next.
            drop(loaded);
            (loaded, doc) = frame::load(&ctx.app, project, page, &here, 1.0).await?;
            for k in kept.get(&here).into_iter().flatten() {
                frame::eval(&loaded, &script, k).await?;
            }
            if i + 1 == steps.len().min(30) && pngs.len() < limit {
                pngs.push(picture(&loaded, &doc).await?);
                pictured.push(format!("{} (the end)", name(&here)));
            }
        }
        log.push(line);
        if failed {
            stopped = true;
            break;
        }
    }
    let mut out = json!({"start": name(start), "end": name(&here), "steps": log});
    if stopped {
        out["stopped"] = json!("at the step that failed");
    }
    if pngs.is_empty() {
        return Ok(Out::Json(out));
    }
    out["pictures"] = json!(pictured);
    Ok(Out::Images { pngs, note: out.to_string() })
}

async fn picture(loaded: &crate::render::Loaded, doc: &frame::FrameDoc) -> Result<Vec<u8>, String> {
    loaded.capture_clip(0.0, 0.0, doc.w, doc.h.min(2400.0), (PICTURE_EDGE / doc.w.max(doc.h.min(2400.0))).min(1.0)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(id: &str, links: &[(&str, &str)]) -> Screen {
        Screen { id: id.into(), name: id.to_uppercase(), links: links.iter().map(|(l, t)| ((*l).into(), (*t).into())).collect() }
    }

    #[test]
    fn a_flow_names_broken_links_dead_ends_and_screens_nobody_reaches() {
        let s = [screen("a", &[("l1", "b"), ("l2", "gone")]), screen("b", &[]), screen("c", &[("l3", "back")]), screen("poster", &[])];
        let v = flow(&s, "a");
        assert_eq!(v["reached"], 2);
        assert_eq!(v["brokenLinks"][0]["id"], "l2");
        assert_eq!(v["deadEnds"], json!([{"frame": "b", "name": "B"}]));
        assert_eq!(v["notReached"], json!([{"frame": "c", "name": "C"}]), "a frame without links is not part of the prototype");
        assert_eq!(first_screen(&s).as_deref(), Some("a"));
        assert_eq!(first_screen(&[screen("x", &[])]), None);
        // In a loop every screen is led to: the first one starts.
        assert_eq!(first_screen(&[screen("x", &[("l", "y")]), screen("y", &[("l", "x")])]).as_deref(), Some("x"));
    }

    #[test]
    fn stress_tries_each_way_and_long_text_at_the_narrowest() {
        assert_eq!(default_widths(1440.0), [375, 768, 1024, 1920]);
        assert_eq!(default_widths(390.0), [320, 375, 430]);
        assert!(default_widths(64.0).is_empty());
        let v = variants(&[768, 375], &["dark".into()], &["empty".into()], true);
        let labels: Vec<String> = v.iter().map(Variant::label).collect();
        assert_eq!(labels, ["768 px wide", "375 px wide", "theme dark", "state empty", "long text", "long text, 375 px wide"]);
        assert!(relevant(&v[2], "low-contrast") && !relevant(&v[2], "overflow"), "a theme changes colours, not layout");
        assert!(relevant(&v[4], "clipped-text") && !relevant(&v[4], "orphan-word"));
    }

    #[test]
    fn a_check_of_many_keeps_replies_short() {
        assert!(frame_report("f", "Home", &[]).is_none());
        let p: Vec<Value> = (0..12).map(|i| json!({"kind": if i < 9 { "overflow" } else { "tiny-text" }, "id": i.to_string()})).collect();
        let v = frame_report("f", "Home", &p).unwrap();
        assert_eq!(v["problems"].as_array().unwrap().len(), PER_FRAME);
        assert_eq!(v["more"], json!({"overflow": 1, "tiny-text": 3}));
    }

    #[test]
    fn only_a_label_that_was_on_one_line_counts_as_wrapped() {
        let w = wrapped(&json!({"a": 1, "b": 2}), &json!({"a": 2, "b": 3, "c": 2}));
        assert_eq!(w.len(), 1);
        assert_eq!(w[0]["id"], "a");
    }
}
