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
    });
    match name {
        "strict" => {
            let mut v = recommended;
            for (k, s) in v.as_object_mut().into_iter().flatten() {
                *s = json!(if k == "color-contrast" { "error" } else { "warning" });
            }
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
