// SPDX-License-Identifier: AGPL-3.0-only
// Runs in the hidden preview window (D-170): the element matching SELECTOR, as plain HTML with
// inline computed styles. Only what differs from the browser's defaults is written (inherited
// properties only where they change), classes and scripts are left behind, and images become
// PNG data so the frame keeps them without the dev server. Sets window.__berylPull to JSON.
;(async (selector) => {
  const out = (v) => {
    window.__berylPull = JSON.stringify(v)
  }
  const root = document.querySelector(selector)
  if (!root) return out({ error: `nothing matches ${selector}` })
  const sandbox = document.createElement('iframe')
  sandbox.style.cssText = 'position:fixed;left:-9999px;top:0;width:800px;height:600px;border:0'
  document.body.appendChild(sandbox)
  const sdoc = sandbox.contentDocument
  sdoc.open()
  sdoc.write('<!doctype html><html><body></body></html>')
  sdoc.close()
  const defaults = new Map()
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
  ])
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
    'box-sizing',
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
    'object-fit',
    'object-position',
    'filter',
    'backdrop-filter',
    'aspect-ratio',
  ]
  const KEEP_ATTRS = new Set([
    'alt',
    'href',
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
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'IFRAME', 'LINK', 'META'])
  const REPLACED = new Set(['IMG', 'SVG', 'VIDEO', 'CANVAS', 'PICTURE', 'INPUT', 'TEXTAREA', 'SELECT'])
  // Form controls do not inherit font in the browser's own styles: always write it.
  const CONTROLS = new Set(['BUTTON', 'INPUT', 'SELECT', 'TEXTAREA'])
  const notes = new Set()
  const images = []
  let count = 0
  const LIMIT = globalThis.__berylLimit ?? 1500

  let missed = 0
  // The Chrome extension (extension/) can also ask for a picture another site keeps to itself.
  const toPng = async (src, w, h) => {
    const data = (await draw(src, w, h)) ?? (await globalThis.__berylImage?.(src).catch(() => null)) ?? null
    if (!data) missed++
    return data
  }
  const draw = (src, w, h) =>
    new Promise((resolve) => {
      const im = new Image()
      im.crossOrigin = 'anonymous'
      im.onload = () => {
        try {
          const scale = Math.min(1, 1600 / Math.max(im.naturalWidth || w || 1, im.naturalHeight || h || 1))
          const c = document.createElement('canvas')
          c.width = Math.max(1, Math.round((im.naturalWidth || w) * scale))
          c.height = Math.max(1, Math.round((im.naturalHeight || h) * scale))
          c.getContext('2d').drawImage(im, 0, 0, c.width, c.height)
          resolve(c.toDataURL('image/png'))
        } catch {
          resolve(null)
        }
      }
      im.onerror = () => resolve(null)
      im.src = src
    })

  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
  const attr = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;')

  function styleOf(el, parentCs, isRoot) {
    const cs = getComputedStyle(el)
    const d = base(el.tagName.toLowerCase())
    const decl = []
    const positioned = cs.position !== 'static'
    for (const p of PROPS) {
      const v = cs.getPropertyValue(p)
      if (!v) continue
      if (['top', 'right', 'bottom', 'left', 'z-index'].includes(p) && (!positioned || v === 'auto')) continue
      if (isRoot && p.startsWith('margin-')) continue
      if (isRoot && (p === 'position' || ['top', 'right', 'bottom', 'left'].includes(p))) continue
      if (p === 'box-sizing') continue
      if (p === 'text-shadow' && v === 'none') continue
      if (INHERITED.has(p)) {
        if (!isRoot && !CONTROLS.has(el.tagName) && parentCs && parentCs.getPropertyValue(p) === v) continue
        if (isRoot && v === d[p] && p !== 'font-family' && p !== 'color' && p !== 'font-size') continue
      } else if (v === d[p]) continue
      if (p.startsWith('border-') && p.endsWith('-color')) {
        const side = p.split('-')[1]
        if (cs.getPropertyValue(`border-${side}-style`) === 'none') continue
      }
      if (p === 'background-image' && v.includes('url(')) continue // handled after, as data
      decl.push([p, v])
    }
    const r = el.getBoundingClientRect()
    const tag = el.tagName
    // Sizes: replaced elements, empty boxes, and boxes narrower than their parent's content.
    const empty = !el.textContent.trim() && !el.querySelector('img,svg,video,canvas')
    const parent = el.parentElement
    const pr = parent?.getBoundingClientRect()
    const pcs = parent && getComputedStyle(parent)
    const inner = pr ? pr.width - parseFloat(pcs.paddingLeft) - parseFloat(pcs.paddingRight) : 0
    const inline = cs.display.startsWith('inline') && !REPLACED.has(tag)
    // As wide as its parent although its flex or grid parent would let it shrink: it asked to be.
    const fills = (own, up) => {
      if (!/flex|grid/.test(up.display) || own.float !== 'none') return false
      if (up.display.includes('flex') && !up.flexDirection.startsWith('column')) return own.flexGrow === '0'
      const align = up.display.includes('grid')
        ? own.justifySelf === 'auto'
          ? up.justifyItems
          : own.justifySelf
        : own.alignSelf === 'auto'
          ? up.alignItems
          : own.alignSelf
      return !/^(normal|stretch|legacy)/.test(align)
    }
    if (isRoot) {
      decl.push(['position', 'relative'])
      // What shows behind a see-through root belongs to the element around it (often <html>).
      const clear = (c) => c === 'transparent' || /, 0\)$/.test(c)
      let up = parent
      while (up && clear(getComputedStyle(up).backgroundColor)) up = up.parentElement
      if (up && clear(cs.backgroundColor) && cs.backgroundImage === 'none')
        decl.push(['background-color', getComputedStyle(up).backgroundColor])
    } else if (!inline && (REPLACED.has(tag) || empty || (pr && r.width < inner - 1) || cs.position === 'absolute')) {
      decl.push(['width', `${Math.round(r.width * 100) / 100}px`])
    } else if (!inline && pr && fills(cs, pcs)) decl.push(['width', '100%'])
    if (!inline && !isRoot && (REPLACED.has(tag) || empty || cs.position === 'absolute'))
      decl.push(['height', `${Math.round(r.height * 100) / 100}px`])
    return { cs, decl }
  }

  const clip = globalThis.__berylClip ?? null
  const inside = (r) => r.bottom > clip.top && r.top < clip.bottom && r.right > clip.left && r.left < clip.right
  const shows = (el) => {
    const r = el.getBoundingClientRect()
    if (inside(r)) return true
    // A zero-size wrapper, or one its content overflows.
    return [...el.children].some((c) => inside(c.getBoundingClientRect()))
  }

  async function walk(el, parentCs, isRoot) {
    if (SKIP.has(el.tagName)) return ''
    const cs0 = getComputedStyle(el)
    if (cs0.display === 'none' || cs0.visibility === 'hidden') return ''
    // Only what is on screen (the extension's Visible part): a box wholly outside is left out,
    // unless something inside it reaches in.
    if (clip && !isRoot && !shows(el)) return ''
    if (++count > LIMIT) {
      notes.add(`Stopped after ${LIMIT} elements`)
      return ''
    }
    const tag = el.tagName.toLowerCase()
    if (tag === 'svg') {
      const r = el.getBoundingClientRect()
      const c = el.cloneNode(true)
      c.removeAttribute('class')
      c.setAttribute('width', String(Math.round(r.width)))
      c.setAttribute('height', String(Math.round(r.height)))
      // currentColor resolves to the colour the app gave it.
      const color = cs0.color
      return c.outerHTML.replace(/currentColor/g, color)
    }
    const pseudo = (w) => {
      const c = getComputedStyle(el, w).content
      return c && c !== 'none' && c !== 'normal'
    }
    if (pseudo('::before') || pseudo('::after')) notes.add('::before and ::after content is not copied')
    const { cs, decl } = styleOf(el, parentCs, isRoot)
    const attrs = []
    for (const a of el.attributes) {
      if (KEEP_ATTRS.has(a.name) || a.name.startsWith('aria-')) attrs.push([a.name, a.value])
    }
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
      if (data && !bg.includes(',')) decl.push(['background-image', `url("${data}")`])
      else notes.add('A background image could not be copied')
    }
    const style = decl.map(([k, v]) => `${k}: ${v}`).join('; ')
    // A pasted <body> tag is dropped with its style: the page's own colours need an element.
    const as = tag === 'body' || tag === 'html' ? 'div' : tag
    const head = `<${as}${attrs.map(([k, v]) => ` ${k}="${attr(v)}"`).join('')}${style ? ` style="${attr(style)}"` : ''}>`
    if (['img', 'br', 'hr', 'input'].includes(tag)) return head
    let inner = ''
    for (const n of el.childNodes) {
      if (n.nodeType === 3) inner += esc(n.textContent)
      else if (n.nodeType === 1) inner += await walk(n, cs, false)
    }
    return `${head}${inner}</${as}>`
  }

  const r = root.getBoundingClientRect()
  if (!clip) scrollTo(0, 0)
  const html = await walk(root, null, true)
  sandbox.remove()
  out({
    html,
    width: Math.round(r.width),
    height: Math.round(Math.max(clip ? clip.bottom - clip.top : r.height, 1)),
    title: document.title,
    images: images.length,
    missed,
    notes: [...notes],
  })
})(SELECTOR)
