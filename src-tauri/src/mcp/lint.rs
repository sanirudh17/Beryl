// SPDX-License-Identifier: AGPL-3.0-only
//! `lint` and `analyze`: design checks run inside the render window on a frame's real layout.
//!
//! The rule set, ids, thresholds and presets follow OpenPencil's linter
//! (packages/core/src/lint, MIT, © Danila Poyarkov and OpenPencil contributors; see NOTICE),
//! rewritten for HTML frames: rules read computed styles and boxes instead of a scene graph.
//! `no-groups` becomes "a wrapper that does nothing"; `no-detached-instances` waits for
//! components (step 7).

use serde_json::{Value, json};

/// Rule id → severity for a preset. Unknown presets fall back to `recommended`.
pub fn preset(name: &str) -> Value {
    let recommended = json!({
        "color-contrast": "error",
        "touch-target-size": "warning",
        "min-text-size": "warning",
        "consistent-spacing": "info",
        "consistent-radius": "info",
        "no-hardcoded-colors": "info",
        "no-default-names": "info",
        "prefer-auto-layout": "info",
        "text-style-required": "info",
        "effect-style-required": "info",
        "no-hidden-layers": "info",
        "no-deeply-nested": "info",
        "no-empty-frames": "info",
        "pixel-perfect": "info",
        "no-groups": "info",
        "no-mixed-styles": "info",
        // Generated-UI tells (the polish guide's ban list, D-196).
        "slop-purple-gradient": "warning",
        "slop-emoji": "warning",
        "slop-glow-text": "warning",
        "slop-button-glow": "warning",
        "slop-nested-glass": "warning",
        "slop-stock-name": "warning",
        "slop-feature-trio": "info",
        "slop-eyebrow": "info",
        "slop-card-soup": "info",
    });
    match name {
        "strict" => {
            let mut v = recommended;
            for (k, s) in v.as_object_mut().into_iter().flatten() {
                *s = json!(if k == "color-contrast" { "error" } else { "warning" });
            }
            v
        }
        "slop" => {
            let mut v = recommended;
            v.as_object_mut().into_iter().for_each(|m| m.retain(|k, _| k.starts_with("slop-")));
            v
        }
        "accessibility" => json!({"color-contrast": "error", "touch-target-size": "error", "min-text-size": "error"}),
        _ => recommended,
    }
}

/// Minimum touch target for a preset: WCAG 2.2 AA (24) by default, AAA (44) for strict and accessibility.
pub fn target_size(name: &str) -> u32 {
    if matches!(name, "strict" | "accessibility") { 44 } else { 24 }
}

/// Runs with `arg = { rules: {id: severity}, target: px, scope: id | null }`.
/// Returns `{ findings: [{rule, severity, id, message, suggest, fix?}], checked }`.
pub const LINT: &str = r#"
const frame = d.body.firstElementChild;
if (!frame) return { findings: [], checked: 0 };
const win = d.defaultView;
const on = (r) => arg.rules[r] && arg.rules[r] !== 'off';
const out = [];
const add = (rule, el, message, suggest, fix) => { if (on(rule)) out.push({ rule, severity: arg.rules[rule], id: el.getAttribute('data-b-id'), message, suggest, ...(fix ? { fix } : {}) }); };
const root = arg.scope ? (frame.querySelector(`[data-b-id="${arg.scope}"]`) || frame) : frame;
const els = [root, ...root.querySelectorAll('[data-b-id]')].filter((e) => e.getAttribute('data-b-id'));
const fr = frame.getBoundingClientRect();
const px = (v) => parseFloat(v) || 0;
const parse = (c) => { const m = c.match(/rgba?\(([^)]+)\)/); if (!m) return null; const p = m[1].split(/[ ,\/]+/).filter(Boolean).map(Number); return { r: p[0], g: p[1], b: p[2], a: p.length > 3 ? p[3] : 1 }; };
const lum = (c) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b); };
const bgOf = (el) => { for (let e = el; e; e = e.parentElement) { const s = win.getComputedStyle(e); const c = parse(s.backgroundColor); if (c && c.a > 0.5) return c; if (s.backgroundImage !== 'none') return null; } return { r: 255, g: 255, b: 255, a: 1 }; };
const SPACE = [0, 1, 2, 4, 8, 12, 16, 20, 24, 32, 40, 48, 56, 64, 80, 96, 128];
const RADII = [0, 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32];
const nearest = (v, list) => list.reduce((b, x) => (Math.abs(x - v) < Math.abs(b - v) ? x : b), list[0]);
// Text a layer owns: its text nodes and those in inline runs (spans, links), not in child layers.
const ownText = (el) => [...el.childNodes].some((n) => (n.nodeType === 3 && n.textContent.trim()) || (n.nodeType === 1 && !n.getAttribute('data-b-id') && ownText(n)));
const paints = (s) => (parse(s.backgroundColor)?.a ?? 0) > 0 || s.backgroundImage !== 'none' || px(s.borderTopWidth) + px(s.borderRightWidth) + px(s.borderBottomWidth) + px(s.borderLeftWidth) > 0 || s.boxShadow !== 'none';
const MEDIA = new Set(['IMG', 'SVG', 'VIDEO', 'CANVAS', 'INPUT', 'TEXTAREA', 'SELECT', 'HR', 'BR', 'IFRAME']);
const INTERACTIVE = 'button, a[href], a, input, select, textarea, [role=button], [role=link], [role=tab], [role=checkbox], [role=switch], [role=menuitem], [role=radio]';
// Tokens: custom properties declared on the frame or any layer.
const rootStyle = frame.getAttribute('style') || '';
const tokens = /--[\w-]+\s*:/.test(rootStyle) || [...frame.querySelectorAll('[style*="--"]')].length > 0;
const usesVar = (el, props) => props.some((p) => (el.style.getPropertyValue(p) || '').includes('var('));
const depthOf = (el) => { let n = 0; for (let e = el; e && e !== frame; e = e.parentElement) n++; return n; };
for (const el of els) {
  const s = win.getComputedStyle(el);
  const r = el.getBoundingClientRect();
  const tag = el.tagName.toUpperCase();
  if (s.display === 'none' || s.visibility === 'hidden') { add('no-hidden-layers', el, 'Hidden layer', 'Delete it if it is not needed'); continue; }
  const text = ownText(el);
  if (text) {
    const size = px(s.fontSize);
    if (size < 12) add('min-text-size', el, `Text size ${size}px is below minimum 12px`, 'Increase to at least 12px for readability', { 'font-size': '12px' });
    const fg = parse(s.color), bg = bgOf(el);
    if (fg && bg) {
      const a = lum(fg), b = lum(bg);
      const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      const large = size >= 24 || (size >= 18.66 && Number(s.fontWeight) >= 700);
      const need = large ? 3 : 4.5;
      if (ratio < need) add('color-contrast', el, `Contrast ${ratio.toFixed(2)}:1 is below ${need}:1`, 'Darken the text or lighten the background (or the reverse on dark)');
    }
    if (tokens && !usesVar(el, ['font', 'font-size', 'font-family'])) add('text-style-required', el, 'Text style is not from the design tokens', 'Use the type tokens (font-size: var(--…))');
    const runs = new Set([...el.querySelectorAll('span, em, strong, b, i')].map((x) => win.getComputedStyle(x).fontSize));
    runs.add(s.fontSize);
    if (runs.size > 2) add('no-mixed-styles', el, `Text mixes ${runs.size} sizes`, 'Split it into separate text layers');
  }
  if (el.matches(INTERACTIVE) && r.width > 0 && (r.width < arg.target || r.height < arg.target))
    add('touch-target-size', el, `Touch target too small: ${Math.round(r.width)}×${Math.round(r.height)}px`, `Resize to at least ${arg.target}×${arg.target}px or add padding`,
      { 'min-width': `${arg.target}px`, 'min-height': `${arg.target}px` });
  // Spacing: only what the layer declares, so browser defaults are not counted.
  const fix = {};
  for (const p of ['padding-top', 'padding-right', 'padding-bottom', 'padding-left', 'margin-top', 'margin-right', 'margin-bottom', 'margin-left', 'gap', 'row-gap', 'column-gap']) {
    if (!el.style.getPropertyValue(p) || el.style.getPropertyValue(p).includes('var(')) continue;
    if ((p === 'row-gap' || p === 'column-gap') && el.style.getPropertyValue('gap')) continue;
    const v = Math.abs(px(s.getPropertyValue(p)));
    if (s.getPropertyValue(p) === 'normal' || SPACE.includes(v) || v % 4 === 0) continue;
    fix[p] = `${nearest(v, SPACE)}px`;
  }
  const bad = Object.keys(fix);
  if (bad.length) add('consistent-spacing', el, `Spacing off the scale: ${bad.map((p) => `${p} ${s.getPropertyValue(p)}`).join(', ')}`, 'Use a multiple of 4px', fix);
  const rad = px(s.borderTopLeftRadius);
  if (el.style.borderRadius && rad > 0 && rad < 999 && rad < Math.min(r.width, r.height) / 2 && !RADII.includes(Math.round(rad * 100) / 100))
    add('consistent-radius', el, `Corner radius ${rad}px is not in scale`, 'Use a radius token or a scale value', { 'border-radius': `${nearest(rad, RADII.slice(1))}px` });
  if (tokens) {
    for (const [p, rule] of [['color', 'no-hardcoded-colors'], ['background', 'no-hardcoded-colors'], ['background-color', 'no-hardcoded-colors'], ['box-shadow', 'effect-style-required']]) {
      const v = el.style.getPropertyValue(p);
      if (v && !v.includes('var(') && /#|rgb|hsl|oklch|\d+px/.test(v)) { add(rule, el, `${p} is not from the design tokens: ${v}`, 'Use a token (var(--…))'); break; }
    }
  }
  if (el !== frame) {
    if (depthOf(el) === 7) add('no-deeply-nested', el, 'Layer nested 7 levels deep (max 6)', 'Flatten the structure');
    const kids = [...el.children].filter((k) => k.getAttribute('data-b-id'));
    if (!kids.length && !text && !MEDIA.has(tag) && !el.querySelector('svg') && !paints(s) && !el.matches(INTERACTIVE)) add('no-empty-frames', el, 'Empty layer', 'Delete it or give it content');
    if (kids.length >= 2 && kids.every((k) => win.getComputedStyle(k).position === 'absolute')) add('prefer-auto-layout', el, 'Children are all positioned absolutely', 'Lay them out with flex or grid');
    if (kids.length === 1 && !text && !paints(s) && !['flex', 'grid', 'inline-flex', 'inline-grid'].includes(s.display) && px(s.paddingTop) + px(s.paddingLeft) + px(s.paddingRight) + px(s.paddingBottom) === 0 && !el.getAttribute('data-b-name'))
      add('no-groups', el, 'Wrapper that does nothing', 'Remove it and keep its child');
    if (kids.length >= 2 && !el.getAttribute('data-b-name') && ['DIV', 'SECTION', 'UL', 'OL', 'NAV', 'HEADER', 'FOOTER', 'ASIDE', 'MAIN', 'ARTICLE'].includes(tag)) add('no-default-names', el, `Unnamed ${tag.toLowerCase()} with ${kids.length} layers`, 'Name it for what it is (rename op)');
    const decl = ['left', 'top', 'width', 'height'].filter((p) => /\d\.\d*[1-9]/.test(el.style.getPropertyValue(p)));
    if (decl.length) add('pixel-perfect', el, `Subpixel values: ${decl.map((p) => `${p}: ${el.style.getPropertyValue(p)}`).join(', ')}`, 'Round to whole pixels',
      Object.fromEntries(decl.map((p) => [p, `${Math.round(px(el.style.getPropertyValue(p)))}px`])));
  }
}
// Generated-UI tells (D-196): the looks that make a design read as made by a model.
const own = (el) => [...el.childNodes].map((n) => (n.nodeType === 3 ? n.textContent : n.nodeType === 1 && !n.getAttribute('data-b-id') ? own(n) : '')).join('');
const oklch = (c) => {
  const lin = (v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const r = lin(c.r), g = lin(c.g), b = lin(c.b);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s2 = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s2, B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s2;
  return { C: Math.hypot(A, B), H: (Math.atan2(B, A) * 180 / Math.PI + 360) % 360 };
};
const PURPLE = (h) => h >= 255 && h <= 335;
const STOCK = ['sarah chen', 'marcus chen', 'michael chen', 'emily chen', 'john doe', 'jane doe', 'john smith', 'jane smith', 'alex johnson', 'sarah johnson', 'emily carter', 'david kim', 'alex rivera', 'jordan lee', 'priya patel', 'acme inc', 'acme corp', 'acme co', 'lorem ipsum'];
// Pictographs, but not typographic arrows (↗ →), ©, ® or ™, which editorial and developer sites
// set as text; any of those in emoji presentation (followed by U+FE0F) still counts.
const EMOJI = /(?:(?![\u2190-\u21FF\u2934\u2935\u2B05-\u2B07\u00A9\u00AE\u2122\u2139])\p{Extended_Pictographic}|\p{Extended_Pictographic}\uFE0F)/u;
const LABELLED = 'h1, h2, h3, h4, h5, h6, button, a, [role=button], [role=link], [role=tab]';
const HEADING = 'h1, h2, h3, h4, h5, h6';
const looksHeading = (e) => e && (e.matches(HEADING) || (Number(win.getComputedStyle(e).fontWeight) >= 600 && px(win.getComputedStyle(e).fontSize) >= 18));
for (const el of els) {
  const s = win.getComputedStyle(el);
  if (s.display === 'none' || s.visibility === 'hidden') continue;
  if (s.backgroundImage.includes('gradient(')) {
    const stops = [...s.backgroundImage.matchAll(/rgba?\([^)]+\)/g)].map((m) => parse(m[0])).filter((c) => c && c.a > 0.2).map(oklch);
    if (stops.length >= 2 && stops.every((o) => o.C > 0.08 && PURPLE(o.H)) && stops.some((o) => o.H >= 270))
      add('slop-purple-gradient', el, 'Purple-to-blue gradient, the most common generated-UI look', 'Use the palette from the taste or tokens; one flat brand colour reads more deliberate');
  }
  const text = own(el).trim();
  if (text && el.matches(LABELLED) && !el.parentElement?.closest(LABELLED) && EMOJI.test(el.textContent))
    add('slop-emoji', el, `Emoji in a ${el.matches(HEADING) ? 'heading' : 'control'}: "${el.textContent.trim().slice(0, 40)}"`, 'Use an icon from search_icons, or no icon');
  if (text && s.textShadow && s.textShadow !== 'none') {
    const glows = s.textShadow.split(/,(?![^(]*\))/).filter((sh) => { const n = (sh.replace(/rgba?\([^)]*\)|#[0-9a-f]+/gi, '').match(/-?[\d.]+px/g) || []).map(px); return n.length >= 3 && n[0] === 0 && n[1] === 0 && n[2] >= 8; });
    if (glows.length) add('slop-glow-text', el, 'Glowing text (a blurred shadow with no offset)', 'Drop the glow; let weight, size and contrast carry emphasis', { 'text-shadow': 'none' });
  }
  if (el.matches(INTERACTIVE) && s.boxShadow && s.boxShadow !== 'none') {
    const layers = s.boxShadow.split(/,(?![^(]*\))/).map((sh) => sh.trim()).filter((sh) => !/\binset\b/i.test(sh));
    // A glow is a soft halo of colour or light all round the control. A soft dark shadow below it
    // (0 2px 12px rgba(0,0,0,.08)) is elevation, and a crisp ring (0 0 0 3px) is focus: neither is.
    const hasGlow = layers.some((sh) => {
      const nums = (sh.replace(/rgba?\([^)]*\)|#[0-9a-f]+/gi, '').match(/-?[\d.]+px/g) || []).map(px);
      if (nums.length < 3) return false;
      const [ox, oy, blur] = nums;
      if (blur < 8 || Math.abs(ox) > 2 || Math.abs(oy) > 4) return false;
      const c = parse(sh);
      if (!c || c.a < 0.12) return false;
      const hi = Math.max(c.r, c.g, c.b) / 255, lo = Math.min(c.r, c.g, c.b) / 255;
      const light = (hi + lo) / 2, sat = hi === lo ? 0 : (hi - lo) / (1 - Math.abs(2 * light - 1));
      return sat >= 0.25 || light >= 0.6;
    });
    if (hasGlow) add('slop-button-glow', el, 'Outer glow on an interactive control', 'Keep buttons quiet: flat fill or 1px hairline with zero outer glow', { 'box-shadow': 'none' });
  }
  const hasGlass = (e, cs) => {
    const bf = cs.backdropFilter || cs.webkitBackdropFilter || 'none';
    const mat = e.getAttribute('data-b-material') || '';
    // Every material is glass of some kind (clear, regular, frosted, tinted, dark, solid) except
    // grain and shaders.
    const glassMat = mat.trim() !== '' && !/(^|[;\s])(kind|preset)\s*:\s*(grain|shader)\b|(^|[;\s])shader\s*:/i.test(mat);
    return (bf !== 'none' && /blur\(/i.test(bf)) || glassMat;
  };
  if (el !== frame && hasGlass(el, s)) {
    let anc = el.parentElement;
    while (anc && anc !== frame.parentElement) {
      if (hasGlass(anc, win.getComputedStyle(anc))) {
        const inlineBf = el.style.getPropertyValue('backdrop-filter') || el.style.getPropertyValue('-webkit-backdrop-filter');
        add(
          'slop-nested-glass',
          el,
          el.matches(INTERACTIVE) ? 'Glass stacked on a button/control inside a glass container' : 'Nested glass surface inside another glass container',
          'Keep glass on the outer shell only; make inner panels and buttons quiet flat or 1px hairline surfaces',
          inlineBf ? { 'backdrop-filter': 'none' } : undefined,
        );
        break;
      }
      anc = anc.parentElement;
    }
  }
  if (text) {
    const lower = text.toLowerCase();
    const hit = STOCK.find((n) => new RegExp(`\\b${n}\\b`).test(lower));
    if (hit) add('slop-stock-name', el, `Placeholder name "${hit.replace(/\b\w/g, (c) => c.toUpperCase())}"`, hit === 'lorem ipsum' ? 'Write real copy for this product' : 'Use a specific, believable name for this product and audience');
    const words = text.split(/\s+/).filter(Boolean);
    const upper = s.textTransform === 'uppercase' || (/[A-Z]/.test(text) && text === text.toUpperCase());
    if (upper && words.length <= 4 && px(s.letterSpacing) >= 0.05 * px(s.fontSize) && looksHeading(el.nextElementSibling))
      add('slop-eyebrow', el, `Eyebrow label over a heading: "${text.slice(0, 32)}"`, 'Keep eyebrows rare; let the heading stand on its own');
  }
  const kids = [...el.children].filter((k) => k.getAttribute('data-b-id') && win.getComputedStyle(k).display !== 'none');
  if (kids.length >= 3 && kids.length <= 6) {
    const rs = kids.map((k) => k.getBoundingClientRect());
    const same = rs.every((r) => Math.abs(r.width - rs[0].width) <= 2 && Math.abs(r.height - rs[0].height) <= 6);
    const card = (k) => !!k.querySelector('svg, img, [data-icon]') && !!k.querySelector('h2, h3, h4, h5, h6, strong, b') && !!k.querySelector('p');
    if (same && rs[0].width > 0 && kids.every(card))
      add('slop-feature-trio', el, `${kids.length} identical cards, each an icon, a title and a line`, 'Vary them: lead with one, show the product, or make it a list');
  }
}
// Card soup (D-234): a boxed panel (rounded, outlined or shadowed, set off from what is behind it)
// inside another, or most of the frame's text in boxes across three or more groups. One grid of
// product cards is fine; boxes everywhere are not.
if (on('slop-card-soup')) {
  const shown = (e) => { const st = win.getComputedStyle(e); return st.display !== 'none' && st.visibility !== 'hidden'; };
  const isCard = (el) => {
    if (el === frame || el.matches(INTERACTIVE) || MEDIA.has(el.tagName.toUpperCase()) || !shown(el)) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 120 || r.height < 48 || r.width >= fr.width * 0.9) return false;
    const st = win.getComputedStyle(el);
    const sides = [st.borderTopWidth, st.borderRightWidth, st.borderBottomWidth, st.borderLeftWidth].map(px);
    const outlined = sides.every((w) => w >= 1);
    const shadow = st.boxShadow !== 'none';
    const own = parse(st.backgroundColor);
    const behind = el.parentElement ? bgOf(el.parentElement) : null;
    const filled = !!own && own.a > 0.5 && !!behind && Math.abs(lum(own) - lum(behind)) > 0.004;
    return (outlined || shadow || filled) && (outlined || shadow || px(st.borderTopLeftRadius) > 0);
  };
  const cards = new Set(els.filter(isCard));
  const cardAbove = (el) => { for (let e = el.parentElement; e && e !== frame; e = e.parentElement) if (cards.has(e)) return e; return null; };
  let nested = 0;
  for (const c of cards) {
    const outer = cardAbove(c);
    if (outer && nested < 3) { nested++; add('slop-card-soup', c, 'A card inside a card', 'Drop the inner box: separate with space, a hairline or type instead'); }
  }
  const top = [...cards].filter((c) => !cardAbove(c));
  const texts = els.filter((e) => shown(e) && ownText(e));
  const inCards = texts.filter((e) => cards.has(e) || cardAbove(e)).length;
  const groups = new Set(top.map((c) => c.parentElement)).size;
  if (top.length >= 5 && groups >= 3 && texts.length >= 8 && inCards / texts.length >= 0.6)
    add('slop-card-soup', root, `${Math.round((100 * inCards) / texts.length)}% of the text sits in ${top.length} boxed cards across ${groups} groups`, 'Keep boxes for what is truly separate; set the rest with space, hairlines and type (search_assets "borderless editorial")');
}
return { checked: els.length, findings: out };
"#;

/// Runs with `arg = { kind: 'colors' | 'type' | 'spacing' | 'clusters' | null }` (null: all four).
pub const ANALYZE: &str = r#"
const frame = d.body.firstElementChild;
if (!frame) return {};
const win = d.defaultView;
const els = [frame, ...frame.querySelectorAll('[data-b-id]')];
const want = (k) => !arg.kind || arg.kind === k;
const px = (v) => parseFloat(v) || 0;
const parse = (c) => { const m = c.match(/rgba?\(([^)]+)\)/); if (!m) return null; const p = m[1].split(/[ ,\/]+/).filter(Boolean).map(Number); return { r: p[0], g: p[1], b: p[2], a: p.length > 3 ? p[3] : 1 }; };
const hex = (c) => '#' + [c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('') + (c.a < 1 ? Math.round(c.a * 255).toString(16).padStart(2, '0') : '');
const count = (m, k, id) => { if (!k) return; const e = m.get(k) || { value: k, uses: 0, ids: [] }; e.uses++; if (e.ids.length < 5) e.ids.push(id); m.set(k, e); };
const list = (m, n = 24) => [...m.values()].sort((a, b) => b.uses - a.uses).slice(0, n);
// Text a layer owns: its text nodes and those in inline runs (spans, links), not in child layers.
const ownText = (el) => [...el.childNodes].some((n) => (n.nodeType === 3 && n.textContent.trim()) || (n.nodeType === 1 && !n.getAttribute('data-b-id') && ownText(n)));
const out = {};
const colors = { text: new Map(), fill: new Map(), border: new Map() };
const type = new Map(), families = new Map(), space = new Map(), shapes = new Map();
for (const el of els) {
  const s = win.getComputedStyle(el);
  if (s.display === 'none') continue;
  const id = el.getAttribute('data-b-id');
  const text = ownText(el);
  if (text) {
    const c = parse(s.color); if (c) count(colors.text, hex(c), id);
    count(type, `${px(s.fontSize)}/${s.lineHeight === 'normal' ? 'normal' : px(s.lineHeight)} ${s.fontWeight} ${s.fontFamily.split(',')[0].replace(/["']/g, '').trim()}`, id);
    count(families, s.fontFamily.split(',')[0].replace(/["']/g, '').trim(), id);
  }
  const bg = parse(s.backgroundColor); if (bg && bg.a > 0) count(colors.fill, hex(bg), id);
  if (px(s.borderTopWidth) > 0) { const b = parse(s.borderTopColor); if (b) count(colors.border, hex(b), id); }
  for (const p of ['padding-top', 'padding-right', 'padding-bottom', 'padding-left', 'row-gap', 'column-gap', 'margin-top', 'margin-bottom']) {
    // Margins only where the design sets them: browser defaults on headings are not choices.
    if (p.startsWith('margin') && !el.style.getPropertyValue(p) && !el.style.margin) continue;
    const v = px(s.getPropertyValue(p)); if (v > 0) count(space, `${v}`, id);
  }
  // Structure signature: tag and the tags of the direct children, for finding repeated groups.
  const kids = [...el.children].filter((k) => k.getAttribute('data-b-id'));
  if (el !== frame && kids.length >= 2) count(shapes, `${el.tagName.toLowerCase()}>${kids.map((k) => k.tagName.toLowerCase()).join('+')}`, id);
}
if (want('colors')) {
  // Near-duplicates: colours closer than a just-noticeable step, usually one token meant twice.
  const all = [...new Set([...colors.text.keys(), ...colors.fill.keys(), ...colors.border.keys()])];
  const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const near = [];
  for (let i = 0; i < all.length; i++) for (let j = i + 1; j < all.length; j++) {
    const a = rgb(all[i]), b = rgb(all[j]);
    const dist = Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    if (dist > 0 && dist < 12) near.push([all[i], all[j]]);
  }
  out.colors = { text: list(colors.text), fill: list(colors.fill), border: list(colors.border), nearDuplicates: near.slice(0, 20) };
}
if (want('type')) {
  const sizes = [...new Set([...type.keys()].map((k) => parseFloat(k)))].sort((a, b) => b - a);
  out.type = { families: list(families), styles: list(type, 30), sizes, tooManySizes: sizes.length > 8 };
}
if (want('spacing')) {
  const vals = list(space, 40);
  out.spacing = { values: vals, offScale: vals.filter((v) => Number(v.value) % 4 !== 0).map((v) => v.value) };
}
if (want('clusters')) {
  out.clusters = list(shapes, 15).filter((c) => c.uses >= 2).map((c) => ({ structure: c.value, uses: c.uses, ids: c.ids, hint: 'Repeated structure: a candidate component' }));
}
return out;
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slop_rules_are_in_recommended_and_slop_presets() {
        let rec = preset("recommended");
        let slop = preset("slop");
        for r in ["slop-purple-gradient", "slop-emoji", "slop-glow-text", "slop-button-glow", "slop-nested-glass", "slop-stock-name", "slop-feature-trio", "slop-eyebrow", "slop-card-soup"] {
            assert!(rec.get(r).is_some(), "{r} missing from recommended");
            assert!(slop.get(r).is_some(), "{r} missing from slop");
            assert!(LINT.contains(&format!("'{r}'")), "{r} is never reported");
        }
        assert!(slop.as_object().unwrap().keys().all(|k| k.starts_with("slop-")));
        assert_eq!(preset("strict")["slop-eyebrow"], "warning");
    }
}
