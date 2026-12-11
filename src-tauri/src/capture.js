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
  const visit = (list) => {
    for (const r of list) {
      if (r.cssRules && !(r instanceof CSSKeyframesRule)) visit(r.cssRules)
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
  for (const r of rules) if (r.selectorText) sheetText.push(r.selectorText)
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
  const pick = () => {
    if (ARGS.selector) return document.querySelector(ARGS.selector)
    const main = document.querySelector('main') || document.body
    for (const sel of [
      '[data-preview]',
      '[class*=preview]',
      '[class*=Preview]',
      '[class*=demo]',
      '[class*=Demo]',
      'figure',
    ]) {
      const c = [...main.querySelectorAll(sel)].filter((e) => visible(e) && fits(e) && holdsDrawing(e))
      if (c.length) return c[0]
    }
    // The first bordered or rounded box holding a drawing or controls, largest first among the
    // top of the page.
    const boxes = [...main.querySelectorAll('div,section,article')].filter((e) => {
      if (!visible(e) || !fits(e) || !holdsDrawing(e)) return false
      const cs = getComputedStyle(e)
      return parseFloat(cs.borderTopWidth) > 0 || parseFloat(cs.borderTopLeftRadius) > 4 || cs.boxShadow !== 'none'
    })
    boxes.sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top)
    return boxes[0] || null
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
  const KEEP_ATTRS = new Set([
    'alt',
    'role',
    'title',
    'type',
    'placeholder',
    'value',
    'name',
    'for',
    'colspan',
    'rowspan',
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
    (r) => r.selectorText && /:(hover|focus-visible|focus)\b/.test(r.selectorText) && r.style,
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
  const statesOf = (el, tag) => {
    for (const r of stateRules) {
      for (const sel of r.selectorText.split(',')) {
        const m = sel.match(/:(hover|focus-visible|focus)\b/)
        if (!m) continue
        const plain = sel.replace(/:(hover|focus-visible|focus)\b/g, '').trim() || '*'
        let ok = false
        try {
          ok =
            el.matches(plain) &&
            !/\s/.test(
              sel
                .slice(sel.indexOf(m[0]))
                .trim()
                .replace(/^:[\w-]+/, ''),
            )
        } catch {}
        if (!ok) continue
        const styles = {}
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
          if (v) styles[p] = v
        }
        if (Object.keys(styles).length)
          states.push({ state: m[1] === 'hover' ? 'hover' : 'focus', name: nameOf(el, tag), styles })
      }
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
      if (p.startsWith('border-') && p.endsWith('-color')) {
        if (cs.getPropertyValue(`border-${p.split('-')[1]}-style`) === 'none') continue
      }
      if (p === 'background-image' && v.includes('url(')) continue
      out.push([p, v])
    }
    return out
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
    } else if (!inline && (REPLACED.has(tag) || empty || (pr && r.width < inner - 1) || cs.position === 'absolute')) {
      out.push(['width', `${round(r.width)}px`])
    }
    if (!inline && !isRoot && (REPLACED.has(tag) || empty || cs.position === 'absolute'))
      out.push(['height', `${round(r.height)}px`])
    // Sizes are border boxes.
    if (out.some(([k]) => k === 'width' || k === 'height') && cs.boxSizing !== 'border-box')
      out.push(['box-sizing', 'border-box'])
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
    c.setAttribute('width', String(round(r.width)))
    c.setAttribute('height', String(round(r.height)))
    if (!c.getAttribute('viewBox') && r.width && r.height)
      c.setAttribute('viewBox', `0 0 ${round(r.width)} ${round(r.height)}`)
    const color = cs0.color
    const ownStyle = []
    if (cs0.display === 'block') ownStyle.push('display: block')
    if (cs0.overflow === 'visible') ownStyle.push('overflow: visible')
    if (ownStyle.length) c.setAttribute('style', ownStyle.join('; '))
    return c.outerHTML.replace(/currentColor/g, tokenOf(color))
  }

  async function walk(el, parentCs, isRoot) {
    if (SKIP.has(el.tagName)) return ''
    const cs = getComputedStyle(el)
    if (cs.display === 'none' || (cs.visibility === 'hidden' && !isRoot)) return ''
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
    for (const a of el.attributes)
      if (KEEP_ATTRS.has(a.name) || a.name.startsWith('aria-')) attrs.push([a.name, a.value])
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
    const outTag = tag === 'a' ? 'span' : tag
    const head = `<${outTag}${attrs.map(([k, v]) => ` ${k}="${attr(v)}"`).join('')}${style ? ` style="${attr(style)}"` : ''}>`
    if (['img', 'br', 'hr', 'input'].includes(tag)) return head
    let inner = pseudo(el, '::before', cs)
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
