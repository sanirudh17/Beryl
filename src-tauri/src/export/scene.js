// SPDX-License-Identifier: AGPL-3.0-only
// The scene of a rendered frame (step 13, D-173): what the browser drew, as a tree of boxes,
// text lines, images and SVG, in frame coordinates. Vector exports (SVG, PPTX, Copy for Figma)
// are built from it in Rust. Anything a vector format cannot hold exactly (filters, backdrop
// blur, rotations, masks, conic gradients) is marked `raster` with the reason; Rust then crops
// that region from a PNG of the frame. Rust calls scene(d, arg): `d` is the design's document,
// `arg` is { maxNodes }.
// biome-ignore lint/correctness/noUnusedVariables: called from Rust (export/mod.rs)
function scene(d, arg) {
  const root = d.body.firstElementChild
  if (!root) return null
  const origin = root.getBoundingClientRect()
  const max = arg?.maxNodes || 20000
  let count = 0
  const win = d.defaultView
  const num = (v) => {
    const n = parseFloat(v)
    return Number.isFinite(n) ? n : 0
  }
  const r2 = (n) => Math.round(n * 100) / 100
  const rect = (r) => ({ x: r2(r.left - origin.left), y: r2(r.top - origin.top), w: r2(r.width), h: r2(r.height) })
  const clear = (c) => !c || c === 'transparent' || /rgba\([^)]*,\s*0\)$/.test(c) || /\/\s*0\)$/.test(c)

  // The baseline of a font, as an offset from the top of its content area (what a text Range's
  // rects cover). Measured once per font.
  const baselines = new Map()
  function baseline(cs) {
    const key = `${cs.fontStyle}|${cs.fontWeight}|${cs.fontSize}|${cs.fontFamily}`
    let b = baselines.get(key)
    if (b !== undefined) return b
    const probe = d.createElement('span')
    probe.style.cssText = `position:absolute;left:-9999px;top:0;line-height:normal;white-space:nowrap;font-style:${cs.fontStyle};font-weight:${cs.fontWeight};font-size:${cs.fontSize};font-family:${cs.fontFamily}`
    probe.textContent = 'Hxg'
    const mark = d.createElement('span')
    mark.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline'
    probe.append(mark)
    d.body.append(probe)
    b = mark.getBoundingClientRect().top - probe.getBoundingClientRect().top
    probe.remove()
    baselines.set(key, b)
    return b
  }

  function transformCase(s, t) {
    if (t === 'uppercase') return s.toUpperCase()
    if (t === 'lowercase') return s.toLowerCase()
    if (t === 'capitalize') return s.replace(/\b\p{L}/gu, (c) => c.toUpperCase())
    return s
  }

  // Text lines of one text node: words grouped by the line they landed on. Lines of one node
  // share `para`, so formats that hold paragraphs (Figma) can put them back together.
  let paraSeq = 0
  function textRuns(node, cs) {
    const text = node.textContent
    if (!text?.trim()) return []
    const range = d.createRange()
    const words = []
    for (const m of text.matchAll(/\S+/g)) {
      range.setStart(node, m.index)
      range.setEnd(node, m.index + m[0].length)
      const rs = range.getClientRects()
      if (!rs.length) continue
      // A word broken across lines (long words, hyphens) keeps each piece.
      if (rs.length === 1) words.push({ s: m[0], r: rs[0] })
      else {
        const at = m.index
        for (let i = 0; i < m[0].length; i++) {
          range.setStart(node, at + i)
          range.setEnd(node, at + i + 1)
          const c = range.getClientRects()[0]
          if (!c) continue
          const last = words[words.length - 1]
          if (last && last.piece === m.index && Math.abs(last.r.top - c.top) < 1) {
            last.s += m[0][i]
            last.r = {
              left: last.r.left,
              top: last.r.top,
              right: c.right,
              bottom: c.bottom,
              width: c.right - last.r.left,
              height: last.r.height,
            }
          } else
            words.push({
              s: m[0][i],
              r: { left: c.left, top: c.top, right: c.right, bottom: c.bottom, width: c.width, height: c.height },
              piece: m.index,
            })
        }
      }
    }
    const lines = []
    for (const w of words) {
      const line = lines[lines.length - 1]
      if (line && Math.abs(line.top - w.r.top) < Math.max(2, w.r.height / 3) && w.r.left >= line.right - 1) {
        line.s += (w.piece !== undefined && line.piece === w.piece ? '' : ' ') + w.s
        line.right = w.r.right
        line.piece = w.piece
      } else lines.push({ s: w.s, left: w.r.left, top: w.r.top, right: w.r.right, h: w.r.height, piece: w.piece })
    }
    const base = baseline(cs)
    const ls = cs.letterSpacing === 'normal' ? 0 : num(cs.letterSpacing)
    const deco = cs.textDecorationLine && cs.textDecorationLine !== 'none' ? cs.textDecorationLine : undefined
    const para = ++paraSeq
    const align = { center: 'center', right: 'right', end: 'right', justify: 'justify' }[cs.textAlign] || 'left'
    // The line pitch as laid out, else the declared line height.
    const lh =
      lines.length > 1 ? r2(lines[1].top - lines[0].top) : cs.lineHeight === 'normal' ? undefined : num(cs.lineHeight)
    // Where the lines wrap: the element's content box, when this text is all it holds.
    let box
    const el = node.parentElement
    if (el && el.childNodes.length === 1) {
      const r = el.getBoundingClientRect()
      const pl = num(cs.paddingLeft) + num(cs.borderLeftWidth)
      const pr = num(cs.paddingRight) + num(cs.borderRightWidth)
      if (r.width - pl - pr > 0) box = { x: r2(r.left + pl - origin.left), w: r2(r.width - pl - pr) }
    }
    return lines.map((l) => ({
      text: transformCase(l.s, cs.textTransform),
      x: r2(l.left - origin.left),
      y: r2(l.top - origin.top),
      w: r2(l.right - l.left),
      h: r2(l.h),
      base: r2(l.top - origin.top + base),
      family: cs.fontFamily,
      size: num(cs.fontSize),
      weight: num(cs.fontWeight) || 400,
      italic: cs.fontStyle === 'italic' || cs.fontStyle.startsWith('oblique'),
      color: cs.color,
      ls: ls || undefined,
      deco,
      para,
      align,
      lh,
      box,
    }))
  }

  // CSS gradients, as far as SVG gradients can hold them; null means "rasterize".
  function splitTop(s) {
    const out = []
    let depth = 0
    let cur = ''
    for (const ch of s) {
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
  function stops(parts) {
    const out = []
    for (const p of parts) {
      const m = p.match(/^(rgba?\([^)]*\)|#[0-9a-f]+|[a-z]+)\s*([-\d.]+%)?\s*([-\d.]+%)?$/i)
      if (!m) return null
      out.push({ c: m[1], p: m[2] !== undefined ? num(m[2]) / 100 : null })
      if (m[3] !== undefined) out.push({ c: m[1], p: num(m[3]) / 100 })
    }
    // Positions missing in between are spread evenly, as CSS does.
    if (out.length && out[0].p === null) out[0].p = 0
    if (out.length && out[out.length - 1].p === null) out[out.length - 1].p = 1
    for (let i = 1; i < out.length; i++) {
      if (out[i].p !== null) continue
      let j = i
      while (out[j].p === null) j++
      const a = out[i - 1].p
      const b = out[j].p
      for (let k = i; k < j; k++) out[k].p = a + ((b - a) * (k - i + 1)) / (j - i + 1)
    }
    return out
  }
  const SIDES = {
    top: 0,
    right: 90,
    bottom: 180,
    left: 270,
    'top right': 45,
    'right top': 45,
    'bottom right': 135,
    'right bottom': 135,
    'bottom left': 225,
    'left bottom': 225,
    'top left': 315,
    'left top': 315,
  }
  function gradient(s) {
    let m = s.match(/^(repeating-)?linear-gradient\((.*)\)$/s)
    if (m) {
      if (m[1]) return null
      const parts = splitTop(m[2])
      let angle = 180
      const first = parts[0]
      if (/^-?[\d.]+(deg|turn|rad|grad)$/.test(first)) {
        const v = num(first)
        angle = first.endsWith('turn')
          ? v * 360
          : first.endsWith('rad')
            ? (v * 180) / Math.PI
            : first.endsWith('grad')
              ? v * 0.9
              : v
        parts.shift()
      } else if (first.startsWith('to ')) {
        const a = SIDES[first.slice(3).trim()]
        if (a === undefined) return null
        angle = a
        parts.shift()
      }
      const st = stops(parts)
      return st ? { kind: 'linear', angle, stops: st } : null
    }
    m = s.match(/^radial-gradient\((.*)\)$/s)
    if (m) {
      const parts = splitTop(m[1])
      let shape = 'ellipse'
      let at = [0.5, 0.5]
      if (!/^(rgba?|#)/.test(parts[0])) {
        const head = parts.shift()
        if (/circle/.test(head)) shape = 'circle'
        const pos = head.match(/at\s+([-\d.]+)%\s+([-\d.]+)%/)
        if (pos) at = [num(pos[1]) / 100, num(pos[2]) / 100]
        else if (/at\s+(?!center)/.test(head)) return null
        if (/closest|\d+px/.test(head)) return null
      }
      const st = stops(parts)
      return st ? { kind: 'radial', shape, at, stops: st } : null
    }
    return null
  }

  function radii(cs) {
    return [cs.borderTopLeftRadius, cs.borderTopRightRadius, cs.borderBottomRightRadius, cs.borderBottomLeftRadius].map(
      (v) => r2(num(v)),
    )
  }

  function shadows(s) {
    if (!s || s === 'none') return undefined
    const out = []
    for (const part of splitTop(s)) {
      const c = part.match(/(rgba?\([^)]*\)|#[0-9a-f]+)/i)
      const rest = part.replace(c ? c[0] : '', '').trim()
      const inset = /\binset\b/.test(rest)
      const n = rest.replace('inset', '').trim().split(/\s+/).map(num)
      out.push({
        x: n[0] || 0,
        y: n[1] || 0,
        blur: n[2] || 0,
        spread: n[3] || 0,
        c: c ? c[0] : 'rgba(0,0,0,1)',
        inset: inset || undefined,
      })
    }
    return out
  }

  // Why an element cannot be drawn as plain vector shapes, or null.
  function needsRaster(cs) {
    if (cs.backdropFilter && cs.backdropFilter !== 'none') return 'background blur'
    if (cs.filter && cs.filter !== 'none') return 'filter'
    if (cs.mixBlendMode && cs.mixBlendMode !== 'normal') return 'blend mode'
    if ((cs.maskImage && cs.maskImage !== 'none') || (cs.webkitMaskImage && cs.webkitMaskImage !== 'none'))
      return 'mask'
    if (cs.clipPath && cs.clipPath !== 'none') return 'clip path'
    if (cs.transform && cs.transform !== 'none') {
      const m = cs.transform.match(/^matrix\(([^)]*)\)$/)
      const v = m ? m[1].split(',').map(num) : null
      if (
        !v ||
        Math.abs(v[0] - 1) > 1e-3 ||
        Math.abs(v[1]) > 1e-3 ||
        Math.abs(v[2]) > 1e-3 ||
        Math.abs(v[3] - 1) > 1e-3
      )
        return 'rotation or scale'
    }
    return null
  }

  function imageData(img) {
    const src = img.currentSrc || img.src
    if (!src) return null
    if (src.startsWith('data:')) return src
    try {
      const c = d.createElement('canvas')
      c.width = img.naturalWidth
      c.height = img.naturalHeight
      c.getContext('2d').drawImage(img, 0, 0)
      return c.toDataURL('image/png')
    } catch {
      return null
    }
  }

  function layout(cs) {
    if (cs.display !== 'flex' && cs.display !== 'inline-flex' && cs.display !== 'grid' && cs.display !== 'inline-grid')
      return undefined
    const grid = cs.display.endsWith('grid')
    return {
      kind: grid ? 'grid' : 'flex',
      dir: cs.flexDirection.startsWith('column') ? 'column' : 'row',
      wrap: cs.flexWrap === 'wrap' || undefined,
      gap: r2(num(cs.rowGap === 'normal' ? 0 : cs.rowGap)),
      colGap: r2(num(cs.columnGap === 'normal' ? 0 : cs.columnGap)),
      pad: [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft].map((v) => r2(num(v))),
      justify: cs.justifyContent,
      align: cs.alignItems,
      cols: grid ? cs.gridTemplateColumns : undefined,
    }
  }

  function walk(el, _parentClip) {
    if (++count > max) return null
    const cs = win.getComputedStyle(el)
    if (cs.display === 'none' || (cs.visibility === 'hidden' && !el.children.length)) return null
    const r = el.getBoundingClientRect()
    const node = { t: 'box', ...rect(r) }
    const id = el.getAttribute('data-b-id')
    if (id) node.id = id
    const name = el.getAttribute('data-b-name')
    if (name) node.name = name
    node.tag = el.localName
    const op = num(cs.opacity)
    if (op < 1) node.opacity = op
    const ras = needsRaster(cs)
    if (ras) {
      node.t = 'raster'
      node.why = ras
      return node
    }
    if (el.localName === 'svg') {
      const clone = el.cloneNode(true)
      clone.removeAttribute('data-b-id')
      clone.setAttribute('width', node.w)
      clone.setAttribute('height', node.h)
      if (!clone.getAttribute('viewBox')) clone.setAttribute('viewBox', `0 0 ${node.w} ${node.h}`)
      node.t = 'svg'
      node.color = cs.color
      node.markup = new XMLSerializer().serializeToString(clone)
      return node
    }
    if (el.localName === 'img') {
      node.t = 'img'
      node.src = imageData(el)
      node.fit = cs.objectFit
      node.radius = radii(cs)
      if (!node.src) {
        node.t = 'raster'
        node.why = 'image could not be read'
      }
      return node
    }
    if (el.localName === 'video' || el.localName === 'canvas' || el.localName === 'iframe') {
      node.t = 'raster'
      node.why = el.localName
      return node
    }
    if (!clear(cs.backgroundColor)) node.bg = cs.backgroundColor
    if (cs.backgroundImage && cs.backgroundImage !== 'none') {
      const layers = splitTop(cs.backgroundImage)
      const fills = []
      for (const l of layers) {
        if (l.startsWith('url(')) {
          const u = l.match(/^url\("?(.*?)"?\)$/)
          fills.push({ kind: 'image', src: u ? u[1] : '', size: cs.backgroundSize, pos: cs.backgroundPosition })
          continue
        }
        const g = gradient(l)
        if (!g) {
          node.t = 'raster'
          node.why = l.startsWith('conic') ? 'conic gradient' : 'complex gradient'
          return node
        }
        fills.push(g)
      }
      // CSS paints the first layer on top; fills are bottom first.
      node.fills = fills.reverse()
    }
    const rad = radii(cs)
    if (rad.some((v) => v > 0)) node.radius = rad
    const bw = [cs.borderTopWidth, cs.borderRightWidth, cs.borderBottomWidth, cs.borderLeftWidth].map(num)
    const bc = [cs.borderTopColor, cs.borderRightColor, cs.borderBottomColor, cs.borderLeftColor]
    const bs = [cs.borderTopStyle, cs.borderRightStyle, cs.borderBottomStyle, cs.borderLeftStyle]
    if (bw.some((w, i) => w > 0 && bs[i] !== 'none' && bs[i] !== 'hidden' && !clear(bc[i]))) {
      node.border = {
        w: bw.map((w, i) => (bs[i] === 'none' || bs[i] === 'hidden' ? 0 : r2(w))),
        c: bc,
        style: bs.find((s) => s !== 'none'),
      }
    }
    if (cs.outlineStyle !== 'none' && num(cs.outlineWidth) > 0 && !clear(cs.outlineColor)) {
      node.outline = { w: num(cs.outlineWidth), c: cs.outlineColor, off: num(cs.outlineOffset) }
    }
    const sh = shadows(cs.boxShadow)
    if (sh) node.shadow = sh
    if (cs.overflow !== 'visible' || cs.overflowX !== 'visible') node.clip = true
    const lay = layout(cs)
    if (lay) node.layout = lay
    node.pos = cs.position
    const kids = []
    for (const c of el.childNodes) {
      if (c.nodeType === 3) {
        if (cs.visibility === 'hidden') continue
        for (const run of textRuns(c, cs)) kids.push({ t: 'text', ...run })
      } else if (c.nodeType === 1) {
        const k = walk(c, node.clip)
        if (k) kids.push(k)
      }
    }
    if (kids.length) node.kids = kids
    return node
  }

  const scene = walk(root, false)
  // The frame's own size (the render window is sized to it); content past it is clipped.
  return { scene, w: d.documentElement.clientWidth, h: d.documentElement.clientHeight, truncated: count > max }
}
