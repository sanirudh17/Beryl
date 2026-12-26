// SPDX-License-Identifier: AGPL-3.0-only
// Runs in the hidden preview window (D-200): one component demo on a live page, as canvas-ready
// HTML. Like pull.js it writes computed styles inline (only what differs from the browser's
// defaults), and it also keeps what makes a component feel alive:
//   - @keyframes the element tree uses (with the animation longhands on each element),
//   - ::before / ::after as real spans named "::before" / "::after",
//   - :hover / :focus-visible rules as component states (returned in `states`),
//   - SVG drawn by CSS (fill, stroke… from classes) as presentation attributes, keeping
//     var(--token, value) where the value is a :root colour token,
//   - images and <canvas> drawings as PNG data.
// ARGS = { selector, theme }. Sets window.__berylCapture to JSON.
;(async (ARGS) => {
  const out = (v) => {
    window.__berylCapture = JSON.stringify(v)
  }
  const notes = new Set()
  const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))

  // ---------- theme ----------
  const sheetText = []
  const rules = []
  // Each style rule's selector with CSS nesting resolved (`&:hover` inside `.btn` is `.btn:hover`).
  const fullSel = new Map()
  const visit = (list, parent) => {
    for (const r of list) {
      let sel = parent
      if (r.selectorText) {
        sel = parent
          ? r.selectorText
              .split(',')
              .map((one) =>
                one.includes('&') ? one.replaceAll('&', `:is(${parent})`) : `:is(${parent}) ${one.trim()}`,
              )
              .join(', ')
          : r.selectorText
        fullSel.set(r, sel)
      }
      if (r.cssRules && !(r instanceof CSSKeyframesRule)) visit(r.cssRules, sel)
      rules.push(r)
    }
  }
  for (const s of document.styleSheets) {
    try {
      visit(s.cssRules)
    } catch {
      notes.add(`A stylesheet from another origin could not be read (${(s.href || '').slice(0, 80)})`)
    }
  }
  for (const r of rules) if (fullSel.has(r)) sheetText.push(fullSel.get(r))
  const hasDarkClass = sheetText.some((s) => /(^|[\s,(])\.dark\b/.test(s))
  const hasDataTheme = sheetText.some((s) => /\[data-theme/.test(s))
  const html = document.documentElement
  if (ARGS.theme) {
    if (hasDarkClass) {
      html.classList.toggle('dark', ARGS.theme === 'dark')
      html.classList.toggle('light', ARGS.theme !== 'dark')
    }
    if (hasDataTheme) html.setAttribute('data-theme', ARGS.theme)
    html.style.colorScheme = ARGS.theme
  }
  try {
    await document.fonts.ready
  } catch {}
  await frames()

  // ---------- picking the element ----------
  const visible = (el) => {
    const r = el.getBoundingClientRect()
    const cs = getComputedStyle(el)
    return r.width > 0 && r.height > 0 && cs.display !== 'none' && cs.visibility !== 'hidden'
  }
  const fits = (el) => {
    const r = el.getBoundingClientRect()
    return r.width >= 120 && r.width <= 1600 && r.height >= 40 && r.height <= 1400
  }
  const holdsDrawing = (el) => el.matches('svg,canvas') || el.querySelector('svg,canvas,button,[role]')
  // A demo box that also holds its code sample: the part that holds the drawing, without the code.
  const narrow = (el) => {
    let c = el
    for (let i = 0; i < 6 && c.querySelector('pre, code'); i++) {
      const kids = [...c.children].filter(
        (k) => visible(k) && fits(k) && holdsDrawing(k) && !k.querySelector('pre, code'),
      )
      if (kids.length) {
        kids.sort((a, b) => {
          const ra = a.getBoundingClientRect()
          const rb = b.getBoundingClientRect()
          return rb.width * rb.height - ra.width * ra.height
        })
        return kids[0]
      }
      const deeper = [...c.children].find((k) => holdsDrawing(k) && k.querySelector('svg, canvas'))
      if (!deeper) break
      c = deeper
    }
    return c
  }
  // A real drawing (a chart, an illustration), not an icon in a tab bar or a copy button.
  const bigDrawing = (el) =>
    [...el.querySelectorAll('svg, canvas')].some((d) => {
      const r = d.getBoundingClientRect()
      return r.width >= 120 && r.height >= 60
    })
  const framed = (e) => {
    const cs = getComputedStyle(e)
    return parseFloat(cs.borderTopWidth) > 0 || parseFloat(cs.borderTopLeftRadius) > 4 || cs.boxShadow !== 'none'
  }
  // A demo's frame often wraps a toolbar ("Preview", "Open in …") around the card that holds the
  // drawing: the card is the component.
  const card = (el) => {
    const drawings = [...el.querySelectorAll('svg, canvas')].filter((d) => {
      const r = d.getBoundingClientRect()
      return r.width >= 120 && r.height >= 60
    })
    if (!drawings.length) return el
    const area = (e) => {
      const r = e.getBoundingClientRect()
      return r.width * r.height
    }
    const inner = [...el.querySelectorAll('div, section, article')].find(
      (e) => framed(e) && visible(e) && drawings.every((d) => e.contains(d)) && area(e) >= 0.5 * area(el),
    )
    return inner ?? el
  }
  const pick = () => {
    if (ARGS.selector) return document.querySelector(ARGS.selector)
    const main = document.querySelector('main') || document.body
    const SELS = ['[data-preview]', '[class*=preview]', '[class*=Preview]', '[class*=demo]', '[class*=Demo]', 'figure']
    // Pass 1 wants a box with a real drawing in it; pass 2 takes controls too (a button demo).
    for (const wants of [bigDrawing, holdsDrawing]) {
      for (const sel of SELS) {
        const c = [...main.querySelectorAll(sel)].filter((e) => visible(e) && fits(e) && wants(e))
        if (c.length) return card(narrow(c[0]))
      }
      // The first bordered or rounded box holding one, from the top of the page.
      const boxes = [...main.querySelectorAll('div,section,article')].filter(
        (e) => visible(e) && fits(e) && wants(e) && framed(e) && !e.closest('pre'),
      )
      boxes.sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top)
      if (boxes[0]) return card(narrow(boxes[0]))
    }
    return null
  }
  const root = pick()
  if (!root)
    return out({
      error: ARGS.selector
        ? `nothing matches ${ARGS.selector}`
        : "no component demo found on this page: pass selector (the demo's box)",
    })
  window.__berylCaptureEl = root
  root.scrollIntoView({ block: 'center', inline: 'center' })
  await frames()
  // Charts grow in on entrance (CSS animations, or springs that rewrite attributes): wait until
  // the drawing stops changing, up to 4 s, so the draft is the settled picture.
  const snapshot = () => {
    let h = 0
    const t = root.innerHTML
    for (let i = 0; i < t.length; i += 7) h = (h * 31 + t.charCodeAt(i)) | 0
    return `${t.length}:${h}`
  }
  {
    const until = performance.now() + 4000
    let last = snapshot()
    let calm = 0
    while (performance.now() < until && calm < 2) {
      await new Promise((r) => setTimeout(r, 250))
      const running = document
        .getAnimations()
        .some((a) => a.playState === 'running' && a.effect?.getTiming().iterations !== Infinity)
      const now = snapshot()
      calm = now === last && !running ? calm + 1 : 0
      last = now
    }
  }

  // ---------- browser defaults (as in pull.js) ----------
  const sandbox = document.createElement('iframe')
  sandbox.style.cssText = 'position:fixed;left:-9999px;top:0;width:800px;height:600px;border:0'
  document.body.appendChild(sandbox)
  const sdoc = sandbox.contentDocument
  sdoc.open()
  sdoc.write('<!doctype html><html><body></body></html>')
  sdoc.close()
  const defaults = new Map()
  const PROPS = [
    'display',
    'position',
    'top',
    'right',
    'bottom',
    'left',
    'z-index',
    'flex-direction',
    'flex-wrap',
    'justify-content',
    'align-items',
    'align-self',
    'align-content',
    'row-gap',
    'column-gap',
    'flex-grow',
    'flex-shrink',
    'flex-basis',
    'order',
    'grid-template-columns',
    'grid-template-rows',
    'grid-column',
    'grid-row',
    'justify-items',
    'justify-self',
    'padding-top',
    'padding-right',
    'padding-bottom',
    'padding-left',
    'margin-top',
    'margin-right',
    'margin-bottom',
    'margin-left',
    'overflow-x',
    'overflow-y',
    'font-family',
    'font-size',
    'font-weight',
    'font-style',
    'line-height',
    'letter-spacing',
    'text-align',
    'text-transform',
    'text-decoration-line',
    'white-space',
    'color',
    'text-shadow',
    'list-style-type',
    'visibility',
    'font-variant-numeric',
    'background-color',
    'background-image',
    'background-size',
    'background-position',
    'background-repeat',
    'border-top-width',
    'border-right-width',
    'border-bottom-width',
    'border-left-width',
    'border-top-style',
    'border-right-style',
    'border-bottom-style',
    'border-left-style',
    'border-top-color',
    'border-right-color',
    'border-bottom-color',
    'border-left-color',
    'border-top-left-radius',
    'border-top-right-radius',
    'border-bottom-right-radius',
    'border-bottom-left-radius',
    'box-shadow',
    'opacity',
    'transform',
    'transform-origin',
    'object-fit',
    'filter',
    'backdrop-filter',
    'aspect-ratio',
    'mix-blend-mode',
    'outline-style',
    'outline-width',
    'outline-color',
    'animation-name',
    'animation-duration',
    'animation-timing-function',
    'animation-delay',
    'animation-iteration-count',
    'animation-direction',
    'animation-fill-mode',
  ]
  const ANIM = new Set(PROPS.filter((p) => p.startsWith('animation-')))
  const base = (tag) => {
    if (!defaults.has(tag)) {
      const el = sdoc.createElement(tag)
      sdoc.body.appendChild(el)
      const cs = sandbox.contentWindow.getComputedStyle(el)
      const d = {}
      for (const p of PROPS) d[p] = cs.getPropertyValue(p)
      defaults.set(tag, d)
    }
    return defaults.get(tag)
  }
  const INHERITED = new Set([
    'color',
    'font-family',
    'font-size',
    'font-weight',
    'font-style',
    'line-height',
    'letter-spacing',
    'text-align',
    'text-transform',
    'white-space',
    'list-style-type',
    'text-shadow',
    'visibility',
    'font-variant-numeric',
  ])
  // Exactly the attributes canvas layers keep (beryl_core::sanitize ATTRIBUTES).
  const KEEP_ATTRS = new Set([
    'title',
    'role',
    'aria-label',
    'aria-hidden',
    'alt',
    'colspan',
    'rowspan',
    'type',
    'value',
    'placeholder',
    'checked',
    'disabled',
    'min',
    'max',
    'step',
    'for',
    'name',
  ])
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'LINK', 'META'])
  const REPLACED = new Set(['IMG', 'SVG', 'VIDEO', 'CANVAS', 'PICTURE', 'INPUT', 'TEXTAREA', 'SELECT', 'IFRAME'])
  const CONTROLS = new Set(['BUTTON', 'INPUT', 'SELECT', 'TEXTAREA'])
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
  const attr = (s) => String(s).replace(/&/g, '&amp;').replace(/"/g, '&quot;')
  const round = (n) => Math.round(n * 100) / 100

  // ---------- colour tokens (for var() in SVG) ----------
  const probe = document.createElement('span')
  document.body.appendChild(probe)
  const resolve = (v) => {
    probe.style.color = ''
    probe.style.color = v
    return probe.style.color ? getComputedStyle(probe).color : null
  }
  const tokens = new Map() // rgb → --name
  const rootCs = getComputedStyle(html)
  const names = new Set()
  for (const r of rules) {
    if (!r.style || !r.selectorText || !/(:root|^html\b|\.dark\b|\[data-theme)/.test(r.selectorText)) continue
    for (const p of r.style) if (p.startsWith('--')) names.add(p)
  }
  for (const n of names) {
    const raw = rootCs.getPropertyValue(n).trim()
    if (!raw || raw.length > 60 || /[;{}]/.test(raw)) continue
    const c = resolve(raw) || resolve(`hsl(${raw})`) || resolve(`oklch(${raw})`)
    if (!c || c === 'rgba(0, 0, 0, 0)') continue
    const prev = tokens.get(c)
    // Chart and colour names win over generic ones (--chart-1 over --border).
    if (!prev || (/chart|color|series|accent|primary/.test(n) && !/chart|color|series/.test(prev))) tokens.set(c, n)
  }
  probe.remove()
  const tokenOf = (v) => (tokens.has(v) ? `var(${tokens.get(v)}, ${v})` : v)

  // ---------- keyframes, hover rules ----------
  const keyframes = new Map()
  const keepKeyframes = (names) => {
    for (const n of names
      .split(',')
      .map((s) => s.trim())
      .filter((s) => s && s !== 'none')) {
      if (keyframes.has(n)) continue
      const k = rules.find((r) => r instanceof CSSKeyframesRule && r.name === n)
      if (k) keyframes.set(n, k.cssText)
      else notes.add(`The animation ${n} is defined where it cannot be read`)
    }
  }
  const stateRules = rules.filter(
    (r) => fullSel.has(r) && /:(hover|focus-visible|focus)\b/.test(fullSel.get(r)) && r.style?.length,
  )
  const states = []
  const named = new Map()
  let nameCount = 0
  const nameOf = (el, tag) => {
    if (!named.has(el)) {
      const label =
        el.getAttribute('aria-label') ||
        el.getAttribute('data-slot') ||
        (typeof el.className === 'string' &&
          el.className.split(/\s+/).find((c) => /^[a-z][\w-]{2,24}$/i.test(c) && !/[:[]/.test(c))) ||
        tag
      named.set(el, `${label} ${++nameCount}`)
    }
    return named.get(el)
  }
  /** Selector lists split at top-level commas (not the ones inside :is(…)). */
  const splitList = (text) => {
    const out = []
    let depth = 0
    let cur = ''
    for (const ch of text) {
      if (ch === '(') depth++
      if (ch === ')') depth--
      if (ch === ',' && depth === 0) {
        out.push(cur.trim())
        cur = ''
      } else cur += ch
    }
    if (cur.trim()) out.push(cur.trim())
    return out
  }
  const INTERACTIVE =
    'button, a, input, select, textarea, summary, label, [role=button], [role=tab], [role=menuitem], [role=link], [role=switch], [role=checkbox], [tabindex]'
  const MAX_STATES = 24
  const statesOf = (el, tag) => {
    // Only what a person points at or tabs to: hover rules on everything else are page chrome.
    if (states.length >= MAX_STATES || !(el.matches(INTERACTIVE) || getComputedStyle(el).cursor === 'pointer')) return
    const found = { hover: {}, focus: {} }
    const now = getComputedStyle(el)
    for (const r of stateRules) {
      for (const sel of splitList(fullSel.get(r))) {
        const all = [...sel.matchAll(/:(hover|focus-visible|focus)\b/g)]
        const last = all[all.length - 1]
        if (!last) continue
        // The state must be on the element itself (not `.group:hover .child`, not inside :not()).
        const rest = sel.slice(last.index + last[0].length)
        if (/^[^(]*[\s>+~]/.test(rest.replace(/\([^)]*\)/g, '')) || /:not\([^)]*$/.test(sel.slice(0, last.index)))
          continue
        const plain = sel.replace(/:(hover|focus-visible|focus)\b/g, '').trim() || '*'
        let ok = false
        try {
          ok = el.matches(plain)
        } catch {}
        if (!ok) continue
        const bucket = found[last[1] === 'hover' ? 'hover' : 'focus']
        for (const p of r.style) {
          let v = r.style.getPropertyValue(p)
          if (!v || p.startsWith('--')) continue
          if (v.includes('var(')) {
            // Resolve the value against this element.
            const t = document.createElement(el.tagName)
            t.style.setProperty(p, v)
            el.parentElement?.appendChild(t)
            v = getComputedStyle(t).getPropertyValue(p)
            t.remove()
          }
          if (v && v !== now.getPropertyValue(p)) bucket[p] = v
        }
      }
    }
    for (const state of ['hover', 'focus']) {
      if (Object.keys(found[state]).length && states.length < MAX_STATES)
        states.push({ state, name: nameOf(el, tag), styles: found[state] })
    }
  }

  // ---------- serialising ----------
  let count = 0
  let pseudoCount = 0
  const images = []
  const toPng = (src, w, h) =>
    new Promise((res) => {
      const im = new Image()
      im.crossOrigin = 'anonymous'
      im.onload = () => {
        try {
          const scale = Math.min(1, 1600 / Math.max(im.naturalWidth || w || 1, im.naturalHeight || h || 1))
          const c = document.createElement('canvas')
          c.width = Math.max(1, Math.round((im.naturalWidth || w) * scale))
          c.height = Math.max(1, Math.round((im.naturalHeight || h) * scale))
          c.getContext('2d').drawImage(im, 0, 0, c.width, c.height)
          res(c.toDataURL('image/png'))
        } catch {
          res(null)
        }
      }
      im.onerror = () => res(null)
      im.src = src
    })

  /** Values in the forms the canvas reads: no transparent shadow layers, flex keywords, and a
   * generic family after web fonts the canvas may not have. */
  function clean(p, v) {
    if (p === 'box-shadow') {
      const layers = v.split(/,(?![^(]*\))/).map((l) => l.trim())
      const kept = layers.filter((l) => !/^rgba\(0, 0, 0, 0\)|^transparent/.test(l))
      return kept.length ? kept.join(', ') : ''
    }
    if (p === 'justify-content' || p === 'align-items' || p === 'align-self' || p === 'align-content') {
      return v.replace(/flow-end/, 'flex-end').replace(/flow-start/, 'flex-start')
    }
    if (p === 'font-family') return fontStack(v)
    return v
  }
  // next/font and friends rename families (calSans, GeistMono): back to the names fonts carry.
  const KNOWN = [
    'Inter',
    'Geist',
    'Manrope',
    'DM Sans',
    'Plus Jakarta Sans',
    'Instrument Sans',
    'Onest',
    'Hedvig Letters Sans',
    'Cal Sans',
    'Space Grotesk',
    'Bricolage Grotesque',
    'Fraunces',
    'Newsreader',
    'Instrument Serif',
    'Hedvig Letters Serif',
    'Halant',
    'Geist Mono',
    'JetBrains Mono',
    'IBM Plex Mono',
    'IBM Plex Sans',
    'Roboto',
    'Roboto Mono',
    'Fira Code',
    'Satoshi',
    'General Sans',
  ]
  const squash = (s) =>
    s
      .toLowerCase()
      .replace(/[^a-z0-9]/g, '')
      .replace(/variable$/, '')
  const known = new Map(KNOWN.map((k) => [squash(k), k]))
  const fontNotes = new Set()
  function fontStack(v) {
    const parts = v.split(',').map((x) => x.trim().replace(/^["']|["']$/g, ''))
    const out = []
    for (const f of parts) {
      if (/fallback$/i.test(f) || /^__/.test(f)) continue
      const k = known.get(squash(f))
      const name = k ?? f
      if (
        !k &&
        !/^(serif|sans-serif|monospace|system-ui|ui-sans-serif|ui-serif|ui-monospace|cursive|-apple-system|BlinkMacSystemFont|Segoe UI|Helvetica|Arial|Times New Roman|Menlo|Consolas|SFMono-Regular|Apple Color Emoji|Segoe UI Emoji|Segoe UI Symbol|Noto Color Emoji)$/i.test(
          f,
        ) &&
        out.length === 0
      )
        fontNotes.add(f)
      if (!out.includes(name)) out.push(name)
    }
    const mono = out.some((f) => /mono|code|consol|menlo/i.test(f))
    if (!out.some((f) => /^(serif|sans-serif|monospace|system-ui|ui-sans-serif|ui-monospace)$/i.test(f)))
      out.push(mono ? 'monospace' : 'sans-serif')
    return out.map((f) => (/\s/.test(f) && !/^[\w-]+$/.test(f) ? `"${f}"` : f)).join(', ')
  }

  function decls(el, cs, parentCs, isRoot, d) {
    const out = []
    const positioned = cs.position !== 'static'
    for (const p of PROPS) {
      const v = cs.getPropertyValue(p)
      if (!v) continue
      if (['top', 'right', 'bottom', 'left', 'z-index'].includes(p) && (!positioned || v === 'auto')) continue
      if (isRoot && (p.startsWith('margin-') || ['position', 'top', 'right', 'bottom', 'left'].includes(p))) continue
      if (p === 'text-shadow' && v === 'none') continue
      if (ANIM.has(p)) {
        if (cs.animationName === 'none') continue
        if (p === 'animation-name') keepKeyframes(v)
        out.push([p, v])
        continue
      }
      if (p === 'transform-origin' && cs.transform === 'none') continue
      if (p.startsWith('outline-') && cs.outlineStyle === 'none') continue
      if (INHERITED.has(p)) {
        if (!isRoot && !CONTROLS.has(el.tagName) && parentCs && parentCs.getPropertyValue(p) === v) continue
        if (isRoot && v === d[p] && !['font-family', 'color', 'font-size'].includes(p)) continue
      } else if (v === d[p]) continue
      // A border side counts only when it is drawn: Tailwind's preflight makes every border
      // `0 solid`, and a style without its width would draw the 3 px default.
      const side = /^border-(top|right|bottom|left)-(style|color)$/.exec(p)
      if (side) {
        const sw = parseFloat(cs.getPropertyValue(`border-${side[1]}-width`))
        if (!(sw > 0) || cs.getPropertyValue(`border-${side[1]}-style`) === 'none') continue
      }
      if (
        /^border-(top|right|bottom|left)-width$/.test(p) &&
        cs.getPropertyValue(p.replace('width', 'style')) === 'none'
      )
        continue
      if (p.startsWith('outline-') && !(parseFloat(cs.outlineWidth) > 0)) continue
      if (p === 'background-image' && v.includes('url(')) continue
      out.push([p, clean(p, v)])
    }
    return out.filter(([, v]) => v !== '')
  }

  // As wide as its parent although its flex or grid parent would let it shrink: it asked to be
  // (pull.js has the same rule).
  function fills(own, up) {
    if (!/flex|grid/.test(up.display) || own.float !== 'none') return false
    if (up.display.includes('flex') && !up.flexDirection.startsWith('column')) return own.flexGrow === '0'
    const grid = up.display.includes('grid')
    const self = grid ? own.justifySelf : own.alignSelf
    const align = self === 'auto' ? (grid ? up.justifyItems : up.alignItems) : self
    return !/^(normal|stretch|legacy)/.test(align)
  }

  function sizeOf(el, cs, isRoot) {
    const r = el.getBoundingClientRect()
    const tag = el.tagName
    const empty = !el.textContent.trim() && !el.querySelector('img,svg,video,canvas')
    const parent = el.parentElement
    const pr = parent?.getBoundingClientRect()
    const pcs = parent && getComputedStyle(parent)
    const inner = pr ? pr.width - parseFloat(pcs.paddingLeft) - parseFloat(pcs.paddingRight) : 0
    const inline = cs.display.startsWith('inline') && !REPLACED.has(tag)
    const out = []
    if (isRoot) {
      out.push(['position', 'relative'], ['width', `${round(r.width)}px`])
    } else if (
      !inline &&
      (REPLACED.has(tag) ||
        empty ||
        (pr && r.width < inner - 1) ||
        cs.position === 'absolute' ||
        // A flex row's children do not stretch across it: one that fills the row says so.
        (pcs?.display.endsWith('flex') && !pcs.flexDirection.startsWith('column') && cs.flexGrow === '0'))
    ) {
      out.push(['width', `${round(r.width)}px`])
    } else if (!inline && pr && fills(cs, pcs)) out.push(['width', '100%'])
    // A box whose children are all positioned (a chart's sized wrapper) or that keeps its height
    // by aspect-ratio would collapse on the canvas: it keeps its drawn height.
    const flowKids = [...el.children].filter((k) => !['absolute', 'fixed'].includes(getComputedStyle(k).position))
    const hasText = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())
    const collapses = !hasText && flowKids.length === 0 && el.children.length > 0
    const ratio = cs.aspectRatio && cs.aspectRatio !== 'auto'
    if (!inline && !isRoot && (REPLACED.has(tag) || empty || cs.position === 'absolute' || collapses || ratio))
      out.push(['height', `${round(r.height)}px`])
    // Sizes are border boxes, and the canvas starts every layer at content-box: always say so.
    if (out.some(([k]) => k === 'width' || k === 'height')) out.push(['box-sizing', 'border-box'])
    return out
  }

  function pseudo(el, which, parentCs) {
    const cs = getComputedStyle(el, which)
    const c = cs.content
    if (!c || c === 'none' || c === 'normal') return ''
    let text = ''
    const m = c.match(/^"(.*)"$/s)
    if (m) text = m[1].replace(/\\"/g, '"')
    else if (!/^(counter|attr|url|open-quote|close-quote)/.test(c) && c !== '""') return ''
    if (c.startsWith('url(')) return ''
    const d = base('span')
    const list = decls(el, cs, parentCs, false, d)
    const w = parseFloat(cs.width)
    const h = parseFloat(cs.height)
    if (cs.position === 'absolute' || (!text && w > 0)) {
      if (w > 0) list.push(['width', `${round(w)}px`])
      if (h > 0) list.push(['height', `${round(h)}px`])
      if ((w > 0 || h > 0) && cs.boxSizing === 'border-box') list.push(['box-sizing', 'border-box'])
    }
    if (cs.display === 'inline' && (w > 0 || h > 0) && !text) list.push(['display', 'inline-block'])
    pseudoCount++
    const style = list.map(([k, v]) => `${k}: ${v}`).join('; ')
    return `<span data-b-name="${which}"${style ? ` style="${attr(style)}"` : ''}>${esc(text)}</span>`
  }

  const SVG_PROPS = [
    'fill',
    'stroke',
    'stroke-width',
    'stroke-dasharray',
    'stroke-dashoffset',
    'stroke-linecap',
    'stroke-linejoin',
    'opacity',
    'fill-opacity',
    'stroke-opacity',
    'stop-color',
    'stop-opacity',
    'font-size',
    'font-family',
    'font-weight',
    'text-anchor',
    'dominant-baseline',
    'letter-spacing',
  ]
  const SVG_SHAPES = new Set([
    'path',
    'rect',
    'circle',
    'ellipse',
    'line',
    'polyline',
    'polygon',
    'text',
    'tspan',
    'stop',
    'g',
    'use',
  ])
  const svgDefault = new Map()
  const svgBase = (tag) => {
    if (!svgDefault.has(tag)) {
      const s = sdoc.createElementNS('http://www.w3.org/2000/svg', 'svg')
      const e = sdoc.createElementNS('http://www.w3.org/2000/svg', tag)
      s.appendChild(e)
      sdoc.body.appendChild(s)
      const cs = sandbox.contentWindow.getComputedStyle(e)
      const d = {}
      for (const p of SVG_PROPS) d[p] = cs.getPropertyValue(p)
      svgDefault.set(tag, d)
    }
    return svgDefault.get(tag)
  }

  function svgOut(el, cs0) {
    const r = el.getBoundingClientRect()
    const c = el.cloneNode(true)
    const src = [el, ...el.querySelectorAll('*')]
    const dst = [c, ...c.querySelectorAll('*')]
    for (let i = 0; i < src.length; i++) {
      const s = src[i]
      const t = dst[i]
      const tag = s.tagName.toLowerCase()
      t.removeAttribute('class')
      t.removeAttribute('style')
      for (const a of [...t.attributes])
        if (a.name.startsWith('data-') || a.name.startsWith('on') || a.name.startsWith('aria-'))
          t.removeAttribute(a.name)
      if (!SVG_SHAPES.has(tag) && i > 0) continue
      const cs = getComputedStyle(s)
      const d = svgBase(tag)
      const parentCs = i > 0 ? getComputedStyle(s.parentElement) : null
      for (const p of SVG_PROPS) {
        const v = cs.getPropertyValue(p)
        if (!v) continue
        const own = s.getAttribute(p)
        const inherited = parentCs && parentCs.getPropertyValue(p) === v && !own
        if (inherited) continue
        if (v === d[p] && !own) continue
        let out = v
        if (['fill', 'stroke', 'stop-color'].includes(p)) {
          if (v.startsWith('url(')) {
            const id = v.match(/#([^"')]+)/)
            out = id ? `url(#${id[1]})` : 'none'
          } else out = tokenOf(v)
        }
        if (p === 'font-family' && tag !== 'text' && tag !== 'tspan' && i > 0) continue
        if (p.startsWith('font-') && !['text', 'tspan', 'svg', 'g'].includes(tag)) continue
        if (p === 'font-family') out = fontStack(v)
        t.setAttribute(p, out)
      }
      // Animation on SVG parts (a drawing line, a pulsing dot) stays.
      if (cs.animationName && cs.animationName !== 'none') {
        keepKeyframes(cs.animationName)
        const anim = [...ANIM].map((p) => `${p}: ${cs.getPropertyValue(p)}`).join('; ')
        const origin = cs.transformBox === 'fill-box' ? '; transform-box: fill-box; transform-origin: center' : ''
        t.setAttribute('style', anim + origin)
      } else if (cs.transform && cs.transform !== 'none' && !s.getAttribute('transform') && i > 0) {
        t.setAttribute(
          'style',
          `transform: ${cs.transform}; transform-box: ${cs.transformBox}; transform-origin: ${cs.transformOrigin}`,
        )
      }
    }
    for (const u of c.querySelectorAll('use')) {
      const ref = u.getAttribute('href') || u.getAttribute('xlink:href')
      if (ref?.startsWith('#')) {
        const target = el.ownerDocument.getElementById(ref.slice(1))
        if (target) {
          const g = document.createElementNS('http://www.w3.org/2000/svg', 'g')
          g.innerHTML = target.innerHTML
          for (const a of u.attributes) if (!['href', 'xlink:href'].includes(a.name)) g.setAttribute(a.name, a.value)
          u.replaceWith(g)
          continue
        }
      }
      u.remove()
      notes.add('An SVG <use> pointing outside the drawing was left out')
    }
    // A short label in HTML inside the drawing (an emoji badge, a value) becomes SVG text: the
    // canvas never embeds HTML in an SVG.
    for (const fo of c.querySelectorAll('foreignObject')) {
      const text = fo.textContent.trim()
      if (!text || text.length > 24 || fo.querySelector('img, svg, video, canvas, input')) continue
      const fw = parseFloat(fo.getAttribute('width')) || 0
      const fh = parseFloat(fo.getAttribute('height')) || 0
      const t = document.createElementNS('http://www.w3.org/2000/svg', 'text')
      t.setAttribute('x', String(round((parseFloat(fo.getAttribute('x')) || 0) + fw / 2)))
      t.setAttribute('y', String(round((parseFloat(fo.getAttribute('y')) || 0) + fh / 2)))
      t.setAttribute('text-anchor', 'middle')
      t.setAttribute('dominant-baseline', 'central')
      t.setAttribute('font-size', `${round(Math.max(8, Math.min(fh * 0.7, 16)))}px`)
      t.textContent = text
      fo.replaceWith(t)
    }
    c.setAttribute('width', String(round(r.width)))
    c.setAttribute('height', String(round(r.height)))
    if (!c.getAttribute('viewBox') && r.width && r.height)
      c.setAttribute('viewBox', `0 0 ${round(r.width)} ${round(r.height)}`)
    const color = cs0.color
    const ownStyle = []
    if (cs0.display === 'block') ownStyle.push('display: block')
    if (cs0.overflow === 'visible') ownStyle.push('overflow: visible')
    // How the drawing sits in its parent: a ring stacked under its label in one grid cell, a
    // drawing pinned by position.
    const AT_DEFAULT = {
      position: 'static',
      'grid-column': 'auto',
      'grid-row': 'auto',
      'align-self': 'auto',
      'justify-self': 'auto',
      'flex-grow': '0',
      'flex-shrink': '1',
      'z-index': 'auto',
      opacity: '1',
    }
    for (const [p, dv] of Object.entries(AT_DEFAULT)) {
      const v = cs0.getPropertyValue(p)
      if (v && v !== dv && !(p === 'grid-column' && v === 'auto / auto') && !(p === 'grid-row' && v === 'auto / auto'))
        ownStyle.push(`${p}: ${v}`)
    }
    if (cs0.position !== 'static')
      for (const p of ['top', 'right', 'bottom', 'left']) {
        const v = cs0.getPropertyValue(p)
        if (v !== 'auto') ownStyle.push(`${p}: ${v}`)
      }
    for (const p of ['margin-top', 'margin-right', 'margin-bottom', 'margin-left']) {
      const v = cs0.getPropertyValue(p)
      if (v !== '0px') ownStyle.push(`${p}: ${v}`)
    }
    if (ownStyle.length) c.setAttribute('style', ownStyle.join('; '))
    return c.outerHTML.replace(/currentColor/g, tokenOf(color))
  }

  async function walk(el, parentCs, isRoot) {
    if (SKIP.has(el.tagName)) return ''
    const cs = getComputedStyle(el)
    if (cs.display === 'none' || (cs.visibility === 'hidden' && !isRoot)) return ''
    // Visually hidden helpers (a native <select>'s twin, skip links): never seen, never kept.
    if (!isRoot) {
      const hr = el.getBoundingClientRect()
      if (cs.position === 'fixed' || (hr.width <= 1 && hr.height <= 1 && !el.querySelector('svg, img'))) return ''
    }
    if (++count > 2500) {
      notes.add('Stopped after 2500 elements')
      return ''
    }
    const tag = el.tagName.toLowerCase()
    if (tag === 'svg') return svgOut(el, cs)
    if (tag === 'canvas') {
      const r = el.getBoundingClientRect()
      let data = null
      try {
        // Drawn pixels only: a WebGL canvas without preserveDrawingBuffer reads back blank.
        const t = document.createElement('canvas')
        t.width = el.width
        t.height = el.height
        const x = t.getContext('2d')
        x.drawImage(el, 0, 0)
        const px = x.getImageData(0, 0, t.width, t.height).data
        let drawn = false
        for (let i = 3; i < px.length; i += 16)
          if (px[i] > 0) {
            drawn = true
            break
          }
        if (drawn) data = el.toDataURL('image/png')
      } catch {}
      if (data) {
        notes.add('A <canvas> drawing became a still image: its motion is not kept')
        const style = [
          ...decls(el, cs, parentCs, isRoot, base('img')),
          ['width', `${round(r.width)}px`],
          ['height', `${round(r.height)}px`],
        ]
          .map(([k, v]) => `${k}: ${v}`)
          .join('; ')
        return `<img data-b-name="canvas drawing" alt="" src="${data}" style="${attr(style)}">`
      }
      notes.add('Draws on a <canvas> (WebGL or another origin): it could not be copied, so a placeholder box stands in')
      return `<div data-b-name="canvas (not copied)" style="width: ${round(r.width)}px; height: ${round(r.height)}px; background: repeating-linear-gradient(45deg, rgba(127,127,127,0.12) 0 8px, transparent 8px 16px)"></div>`
    }
    if (tag === 'video' || tag === 'iframe') {
      const r = el.getBoundingClientRect()
      notes.add(`A <${tag}> is not copied; a placeholder box stands in`)
      return `<div data-b-name="${tag} (not copied)" style="width: ${round(r.width)}px; height: ${round(r.height)}px; background: rgba(127,127,127,0.15)"></div>`
    }
    statesOf(el, tag)
    const d = base(tag)
    const list = [...decls(el, cs, parentCs, isRoot, d), ...sizeOf(el, cs, isRoot)]
    const attrs = []
    for (const a of el.attributes) if (KEEP_ATTRS.has(a.name)) attrs.push([a.name, a.value])
    if (named.has(el)) attrs.push(['data-b-name', named.get(el)])
    if (tag === 'img') {
      const r = el.getBoundingClientRect()
      const data = await toPng(el.currentSrc || el.src, r.width, r.height)
      if (data) {
        attrs.push(['src', data])
        images.push(1)
      } else notes.add('An image could not be copied (another origin without CORS)')
    }
    const bg = cs.getPropertyValue('background-image')
    if (bg.includes('url(')) {
      const m = bg.match(/url\(["']?([^"')]+)["']?\)/)
      const r = el.getBoundingClientRect()
      const data = m && (await toPng(m[1], r.width, r.height))
      if (data && !bg.includes(',')) list.push(['background-image', `url("${data}")`])
      else notes.add('A background image could not be copied')
    }
    const style = list.map(([k, v]) => `${k}: ${v}`).join('; ')
    // Links and custom elements (an animated number) have no canvas layer of their own.
    const outTag = tag === 'a' ? 'span' : tag.includes('-') ? (cs.display.startsWith('inline') ? 'span' : 'div') : tag
    const head = `<${outTag}${attrs.map(([k, v]) => ` ${k}="${attr(v)}"`).join('')}${style ? ` style="${attr(style)}"` : ''}>`
    if (['img', 'br', 'hr', 'input'].includes(tag)) return head
    let inner = pseudo(el, '::before', cs)
    // A custom element that draws into its shadow root (an animated number): its text as shown.
    if (el.shadowRoot && !el.childElementCount && !el.textContent.trim()) {
      // Only the characters drawn inside the box: rolling digits keep the others stacked out of
      // view, and the shadow's <style> is text too.
      const box = el.getBoundingClientRect()
      let seen = ''
      const tw = document.createTreeWalker(el.shadowRoot, NodeFilter.SHOW_TEXT)
      const range = document.createRange()
      for (let n = tw.nextNode(); n; n = tw.nextNode()) {
        if (n.parentElement?.closest('style') || !n.textContent.trim()) continue
        range.selectNodeContents(n)
        for (const rc of range.getClientRects()) {
          const cy = rc.top + rc.height / 2
          const cx = rc.left + rc.width / 2
          if (cy > box.top && cy < box.bottom && cx > box.left - 2 && cx < box.right + 2) {
            seen += n.textContent
            break
          }
        }
      }
      const shown = el.getAttribute('aria-label') || seen.replace(/\s+/g, ' ').trim()
      if (shown && shown.length <= 60) inner += esc(shown)
    }
    for (const n of el.childNodes) {
      if (n.nodeType === 3) inner += esc(n.textContent)
      else if (n.nodeType === 1) inner += await walk(n, cs, false)
    }
    inner += pseudo(el, '::after', cs)
    return `${head}${inner}</${outTag}>`
  }

  // The colour behind the component, for comparing it with the draft.
  let ground = 'rgb(255, 255, 255)'
  for (let e = root; e; e = e.parentElement) {
    const b = getComputedStyle(e).backgroundColor
    if (b && b !== 'rgba(0, 0, 0, 0)' && b !== 'transparent') {
      ground = b
      break
    }
  }
  const r = root.getBoundingClientRect()
  let body = await walk(root, null, true)
  sandbox.remove()
  if (keyframes.size) body = `<style>${[...keyframes.values()].join('\n')}</style>${body}`
  if (fontNotes.size)
    notes.add(
      `Uses fonts the canvas may not have: ${[...fontNotes].join(', ')}. Install an open-licence copy to the library (kind font), or swap in a bundled family`,
    )
  out({
    html: body,
    x: r.left,
    y: r.top,
    width: Math.round(r.width),
    height: Math.round(Math.max(r.height, 1)),
    title: document.title,
    theme: ARGS.theme || null,
    ground,
    hasDark: hasDarkClass || hasDataTheme,
    keyframes: keyframes.size,
    pseudo: pseudoCount,
    states,
    images: images.length,
    notes: [...notes],
  })
})(ARGS)
