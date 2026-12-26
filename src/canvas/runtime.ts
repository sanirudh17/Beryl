// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The script that runs inside every frame (ARCHITECTURE §3). A frame is an iframe sandboxed with
 * `allow-scripts` only: no same-origin, so it cannot reach the app, its storage or IPC. It builds
 * the frame's DOM from engine nodes, applies patches by `data-b-id`, reports layout rects,
 * previews uncommitted styles during drags, and hosts inline text editing.
 *
 * The function is serialized with `toString()` into the frame's srcdoc, so it must not use
 * anything from module scope. Design text is data: the runtime never evaluates node content.
 */

export type RectEntry = [id: string, x: number, y: number, w: number, h: number]

/** Messages from the canvas into a frame. */
export type ToFrame =
  /** `enter`: an agent just made this frame, so it arrives softly (D-225). */
  | { t: 'init'; frame: string; nodes: unknown[]; enter?: boolean }
  /** `smooth`: an agent's change, which crossfades in instead of jumping (D-225). */
  | { t: 'patch'; put: unknown[]; del: string[]; smooth?: boolean }
  | { t: 'preview'; id: string; style: [string, string][] | null }
  | { t: 'edit'; id: string }
  | { t: 'endEdit' }
  | { t: 'computed'; id: string; props: string[] }
  | { t: 'fonts'; faces: { family: string; weight: string; style: string; data: ArrayBuffer }[] }
  | { t: 'tokens'; css: string }
  | { t: 'live'; on: boolean }
  /** Still frames (D-160): a frame plays its motion while selected and holds it 1 s after it settles otherwise. */
  | { t: 'play'; on: boolean }
  /** The timeline (D-272): the frame at one moment of its motion; null gives it back. */
  | { t: 'seek'; ms: number | null }
  /** Rich text while editing (D-161): a mark on the selection; `keep` holds the edit while the host takes focus. */
  | {
      t: 'format'
      cmd: 'bold' | 'italic' | 'underline' | 'strike' | 'code' | 'link' | 'unlink' | 'color'
      value?: string
    }
  | { t: 'keep' }
  /** Materials (D-165): CSS, SVG filter defs, and the layers that keep their text readable. */
  | { t: 'materials'; css: string; defs: string; contrast: string[] }
  /** Playing shaders (D-203): this tick's picture of each moving shader layer; `stop` clears them. */
  | { t: 'shaderFrame'; frames: { id: string; bitmap: ImageBitmap }[]; stop?: boolean }

/** Messages from a frame to the canvas. */
export type FromFrame =
  | { t: 'ready' }
  /** `solid`: it paints an opaque box, corner to corner, so nothing behind it shows (D-284). */
  | { t: 'rects'; rects: RectEntry[]; height: number; solid: boolean }
  | { t: 'text'; id: string; runs: { text: string; br?: boolean; marks?: Record<string, string> }[] }
  | { t: 'editEnd'; id: string }
  | { t: 'computed'; id: string; values: Record<string, string> }

export function frameRuntime(): void {
  type N = {
    id: string
    kind: string
    tag: string
    parent: string | null
    order: string
    attrs: [string, string][]
    style: [string, string][]
    text: { text: string; br?: boolean; marks?: Record<string, string> }[]
    svg: string | null
    hidden: boolean
    root?: string | null
    link?: [string, string][]
  }
  const MARKS = ['a', 'strong', 'b', 'em', 'i', 'u', 's', 'mark', 'small', 'sub', 'sup', 'code', 'span']
  const host = window.parent
  const nodes = new Map<string, N>()
  const els = new Map<string, Element>()
  let frameId = ''
  let editing: string | null = null
  let pendingEdit: string | null = null
  let queued = false

  const post = (m: unknown) => host.postMessage(m, '*')

  function measure() {
    if (queued) return
    queued = true
    requestAnimationFrame(() => {
      queued = false
      const root = els.get(frameId)
      if (!root) return
      const o = root.getBoundingClientRect()
      const rects: [string, number, number, number, number][] = []
      const r2 = (v: number) => Math.round(v * 100) / 100
      for (const [id, el] of els) {
        const r = el.getBoundingClientRect()
        rects.push([id, r2(r.left - o.left), r2(r.top - o.top), r2(r.width), r2(r.height)])
      }
      post({ t: 'rects', rects, height: Math.ceil(root.scrollHeight), solid: isSolid(root, o) })
    })
  }

  /** Whether nothing behind the frame can show through it. Unsure counts as no. */
  function isSolid(root: Element, box: DOMRect) {
    const s = getComputedStyle(root)
    return (
      /^rgb\(/.test(s.backgroundColor) &&
      s.backgroundClip === 'border-box' &&
      s.opacity === '1' &&
      s.visibility === 'visible' &&
      s.borderRadius === '0px' &&
      s.transform === 'none' &&
      s.filter === 'none' &&
      s.clipPath === 'none' &&
      s.maskImage === 'none' &&
      s.mixBlendMode === 'normal' &&
      box.left <= 0 &&
      box.top <= 0 &&
      box.right >= innerWidth &&
      box.bottom >= innerHeight &&
      !root.getAnimations().length
    )
  }

  function styleText(style: [string, string][]) {
    return style.map(([k, v]) => `${k}: ${v}`).join('; ')
  }

  /** What an svg layer's own markup puts on its root (viewBox, width, height, style): kept as is. */
  const svgRoots = new WeakMap<Element, { names: Set<string>; style: string }>()

  function setAttrs(el: Element, n: N, isNew = false) {
    const own = svgRoots.get(el)
    let keep: Set<string> | null = null
    if (!isNew) {
      keep = new Set(n.attrs.map(([k]) => k))
      for (const a of [...el.attributes]) {
        if (a.name.startsWith('data-b-') || a.name === 'style' || a.name === 'contenteditable') continue
        if (!keep.has(a.name) && !own?.names.has(a.name)) el.removeAttribute(a.name)
      }
    }
    for (const [k, v] of n.attrs) {
      // Event handlers never reach the engine; refuse them here too.
      if (/^on/i.test(k)) continue
      if (isNew && !own) el.setAttribute(k, v)
      else if (el.getAttribute(k) !== v) el.setAttribute(k, v)
    }
    if (!isNew || own?.style || n.style.length) {
      const css = own?.style ? [own.style, styleText(n.style)].filter(Boolean).join('; ') : styleText(n.style)
      if (isNew && !own?.style) {
        if (css) el.setAttribute('style', css)
      } else if ((el.getAttribute('style') ?? '') !== css) {
        if (css) el.setAttribute('style', css)
        else el.removeAttribute('style')
      }
    }
    if (n.hidden) el.setAttribute('data-b-hidden', '')
    else if (!isNew) el.removeAttribute('data-b-hidden')
    const links = n.link
    if (!isNew || links?.length) {
      // A dark frame switches its tokens to their dark values (D-156).
      const linkOf = (k: string) => links?.find(([x]) => x === k)?.[1]
      const theme = linkOf('theme')
      if (theme) el.setAttribute('data-b-theme', theme)
      else if (!isNew) el.removeAttribute('data-b-theme')
      // Instances (D-158): states are CSS on these; behaviours make them work when live.
      for (const k of ['instance', 'src', 'state', 'behaviour']) {
        const v = linkOf(k)
        if (v) el.setAttribute(`data-b-${k}`, v)
        else if (!isNew) el.removeAttribute(`data-b-${k}`)
      }
      const b = linkOf('behaviour')
      if (b) {
        const hasAttr = (name: string) => (keep ? keep.has(name) : n.attrs.some(([k]) => k === name))
        const role = ROLES[b]
        if (role && !hasAttr('role')) el.setAttribute('role', role)
        if (b !== 'textfield' && !hasAttr('tabindex')) el.setAttribute('tabindex', '0')
        if ((b === 'switch' || b === 'checkbox') && !hasAttr('aria-checked'))
          el.setAttribute('aria-checked', String(linkOf('state') === 'checked'))
      }
    }
  }

  const ROLES: Record<string, string> = {
    button: 'button',
    switch: 'switch',
    checkbox: 'checkbox',
    slider: 'slider',
    tabs: 'tablist',
    textfield: 'textbox',
    select: 'combobox',
    dialog: 'dialog',
  }

  // ---------- live: working controls (D-158) ----------

  let live = false
  const setState = (e: Element, s: string) =>
    s ? e.setAttribute('data-b-state', s) : e.removeAttribute('data-b-state')
  const sliderTo = (r: HTMLElement, v: number) => {
    const x = Math.max(0, Math.min(100, Math.round(v)))
    r.setAttribute('aria-valuenow', String(x))
    r.style.setProperty('--b-value', String(x))
  }
  document.addEventListener(
    'click',
    (ev) => {
      if (!live) return
      const t = ev.target as Element
      const r = t.closest('[data-b-behaviour]') as HTMLElement | null
      if (!r) return
      const b = r.getAttribute('data-b-behaviour')
      if (b === 'switch' || b === 'checkbox') {
        const on = r.getAttribute('data-b-state') !== 'checked'
        setState(r, on ? 'checked' : '')
        r.setAttribute('aria-checked', String(on))
      } else if (b === 'tabs') {
        let tab: Element | null = t
        while (tab && tab.parentElement !== r) tab = tab.parentElement
        if (tab)
          for (const c of r.children) {
            setState(c, c === tab ? 'selected' : '')
            c.setAttribute('aria-selected', String(c === tab))
          }
      } else if (b === 'select' || b === 'dialog') setState(r, r.getAttribute('data-b-state') === 'open' ? '' : 'open')
      else if (b === 'slider') {
        const box = r.getBoundingClientRect()
        sliderTo(r, ((ev.clientX - box.left) / Math.max(1, box.width)) * 100)
      } else if (b === 'textfield') {
        const field = (r.querySelector('[data-b-src]') as HTMLElement | null) ?? r
        field.setAttribute('contenteditable', 'plaintext-only')
        field.focus()
      } else if (b === 'button') {
        setState(r, 'pressed')
        setTimeout(() => setState(r, ''), 160)
      }
    },
    true,
  )
  document.addEventListener(
    'keydown',
    (ev) => {
      if (!live) return
      const r = (ev.target as Element).closest?.('[data-b-behaviour]') as HTMLElement | null
      if (!r) return
      const b = r.getAttribute('data-b-behaviour')
      if (ev.key === 'Escape' && r.getAttribute('data-b-state') === 'open') setState(r, '')
      if ((ev.key === ' ' || ev.key === 'Enter') && ev.target === r && b !== 'textfield') {
        ev.preventDefault()
        r.click()
      }
      if (b === 'slider' && (ev.key === 'ArrowRight' || ev.key === 'ArrowLeft')) {
        ev.preventDefault()
        sliderTo(r, Number(r.getAttribute('aria-valuenow') ?? 50) + (ev.key === 'ArrowRight' ? 5 : -5))
      }
    },
    true,
  )

  function renderRuns(el: Element, runs: N['text']) {
    el.textContent = ''
    for (const r of runs) {
      if (r.br) {
        el.appendChild(document.createElement('br'))
        continue
      }
      let node: Node = document.createTextNode(r.text)
      const marks = r.marks ?? {}
      for (const m of [...MARKS].reverse()) {
        if (!(m in marks)) continue
        const w = document.createElement(m)
        const v = marks[m] ?? ''
        if (m === 'a' && v) w.setAttribute('href', v)
        if (m === 'span' && v) w.setAttribute('style', v)
        w.appendChild(node)
        node = w
      }
      el.appendChild(node)
    }
  }

  function make(n: N): Element {
    if (n.kind === 'svg' && n.svg) {
      const t = document.createElement('template')
      t.innerHTML = n.svg
      const svg = t.content.firstElementChild
      if (svg) {
        svgRoots.set(svg, {
          names: new Set([...svg.attributes].map((a) => a.name)),
          style: svg.getAttribute('style') ?? '',
        })
        return svg
      }
    }
    if (n.tag === '#text') {
      const s = document.createElement('span')
      s.setAttribute('data-b-run', '')
      return s
    }
    return document.createElement(n.kind === 'frame' ? 'div' : n.tag)
  }

  function put(n: N) {
    const prev = nodes.get(n.id)
    nodes.set(n.id, n)
    let el = els.get(n.id)
    const remake =
      !el || !prev || prev.tag !== n.tag || prev.kind !== n.kind || (n.kind === 'svg' && prev.svg !== n.svg)
    if (remake) {
      const fresh = make(n)
      fresh.setAttribute('data-b-id', n.id)
      if (n.kind === 'frame') fresh.setAttribute('data-b-frame', '')
      if (el) {
        // Keep the children of a container whose tag changed.
        if (n.kind !== 'text' && n.kind !== 'svg') while (el.firstChild) fresh.appendChild(el.firstChild)
        el.replaceWith(fresh)
      }
      el = fresh
      els.set(n.id, el)
    }
    if (!el) return
    setAttrs(el, n, remake)
    if (n.kind === 'text' && editing !== n.id) renderRuns(el, n.text)
  }

  function drop(id: string) {
    nodes.delete(id)
    const el = els.get(id)
    els.delete(id)
    el?.remove()
  }

  /** Puts every child element of the given parents in node order. */
  function place(parents: Set<string>) {
    const kids = new Map<string, N[]>()
    for (const n of nodes.values()) {
      if (!n.parent || !parents.has(n.parent)) continue
      let l = kids.get(n.parent)
      if (!l) {
        l = []
        kids.set(n.parent, l)
      }
      l.push(n)
    }
    for (const p of parents) {
      const pel = els.get(p)
      if (!pel) continue
      const list = (kids.get(p) ?? []).sort((a, b) =>
        a.order < b.order ? -1 : a.order > b.order ? 1 : a.id < b.id ? -1 : 1,
      )
      let cursor: ChildNode | null = pel.firstChild
      for (const n of list) {
        const el = els.get(n.id)
        if (!el) continue
        if (el === cursor) {
          cursor = cursor.nextSibling
          continue
        }
        pel.insertBefore(el, cursor)
      }
    }
  }

  // Breakpoints (D-162): each node's `bp-<width>` link as a container query on the frame root.
  // ---- Legibility on materials (D-165) ------------------------------------------------------
  let contrastIds: string[] = []

  function lum(r: number, g: number, b: number) {
    const f = (c: number) => {
      const v = c / 255
      return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
    }
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
  }
  function rgbs(s: string): number[][] {
    return [...s.matchAll(/rgba?\(([\d.]+)[, ]+([\d.]+)[, ]+([\d.]+)(?:[, /]+([\d.]+))?/g)].map((x) => [
      Number(x[1]),
      Number(x[2]),
      Number(x[3]),
      x[4] == null ? 1 : Number(x[4]),
    ])
  }
  /** The brightness behind a layer: images are sampled, colours and gradients read. */
  function behind(el: Element): number | null {
    const r = el.getBoundingClientRect()
    const under = document.elementsFromPoint(r.left + r.width / 2, r.top + r.height / 2)
    for (const u of under) {
      if (u === el || el.contains(u) || u.id === 'b-mat-defs') continue
      if (u instanceof HTMLImageElement && u.complete) {
        try {
          const c = document.createElement('canvas')
          c.width = 8
          c.height = 8
          const ctx = c.getContext('2d')
          const ir = u.getBoundingClientRect()
          const sx = ((r.left - ir.left) / ir.width) * u.naturalWidth
          const sy = ((r.top - ir.top) / ir.height) * u.naturalHeight
          ctx?.drawImage(
            u,
            sx,
            sy,
            (r.width / ir.width) * u.naturalWidth,
            (r.height / ir.height) * u.naturalHeight,
            0,
            0,
            8,
            8,
          )
          const d = ctx?.getImageData(0, 0, 8, 8).data
          if (d) {
            let sum = 0
            for (let i = 0; i < d.length; i += 4) sum += lum(d[i] ?? 0, d[i + 1] ?? 0, d[i + 2] ?? 0)
            return sum / 64
          }
        } catch {
          return 0.5
        }
      }
      const cs = getComputedStyle(u)
      const stops = rgbs(cs.backgroundImage).filter((c) => (c[3] ?? 1) > 0.3)
      if (stops.length) return stops.reduce((a, c) => a + lum(c[0] ?? 0, c[1] ?? 0, c[2] ?? 0), 0) / stops.length
      const bg = rgbs(cs.backgroundColor)[0]
      if (bg && (bg[3] ?? 1) > 0.3) return lum(bg[0] ?? 0, bg[1] ?? 0, bg[2] ?? 0)
    }
    return 1
  }
  /** Sets each readable layer's scrim: the least veil that gives its text 4.5:1. */
  function scrims() {
    let css = ''
    for (const id of contrastIds) {
      const el = els.get(id)
      if (!el) continue
      const text = (el.querySelector('p,h1,h2,h3,h4,h5,h6,span,a,li,label,button') ?? el) as Element
      const tc = rgbs(getComputedStyle(text).color)[0] ?? [0, 0, 0, 1]
      const lt = lum(tc[0] ?? 0, tc[1] ?? 0, tc[2] ?? 0)
      const lb = behind(el)
      if (lb == null) continue
      const ratio = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
      const dark = lt > 0.4
      let alpha = 0
      for (let a = 0; a <= 0.85; a += 0.05) {
        alpha = a
        const mixed = dark ? lb * (1 - a) : lb * (1 - a) + a
        if (ratio(lt, mixed) >= 4.5) break
      }
      if (alpha > 0)
        css += `[data-b-id="${id}"]{--b-scrim:rgb(${dark ? '0 0 0' : '255 255 255'} / ${alpha.toFixed(2)})}`
    }
    let tag = document.getElementById('b-scrim')
    if (!tag) {
      tag = document.createElement('style')
      tag.id = 'b-scrim'
      document.head.appendChild(tag)
    }
    if (tag.textContent !== css) tag.textContent = css
  }

  function responsive() {
    const by = new Map<number, string>()
    for (const n of nodes.values())
      for (const [k, v] of n.link ?? [])
        if (k.startsWith('bp-'))
          by.set(
            Number(k.slice(3)),
            `${by.get(Number(k.slice(3))) ?? ''}[data-b-id="${n.id}"]{${v
              .split(';')
              .filter(Boolean)
              .map((d) => `${d}!important`)
              .join(';')}}`,
          )
    const css = [...by]
      .sort((a, b) => b[0] - a[0])
      .map(([w, r]) => `@container (max-width: ${w}px){${r}}`)
      .join('')
    let tag = document.getElementById('b-bp')
    if (!css && !tag) return
    if (!tag) {
      tag = document.createElement('style')
      tag.id = 'b-bp'
      document.head.appendChild(tag)
    }
    if (tag.textContent !== css) tag.textContent = css
  }

  function apply(puts: N[], dels: string[]) {
    const parents = new Set<string>()
    for (const id of dels) {
      const n = nodes.get(id)
      if (n?.parent) parents.add(n.parent)
      drop(id)
    }
    for (const n of puts) {
      if (n.id !== frameId && n.root && n.root !== frameId) {
        // Moved to another frame.
        drop(n.id)
        continue
      }
      const prev = nodes.get(n.id)
      if (prev?.parent && prev.parent !== n.parent) parents.add(prev.parent)
      put(n)
      if (n.parent) parents.add(n.parent)
      if (n.kind !== 'text' && n.kind !== 'svg') parents.add(n.id)
    }
    place(parents)
    responsive()
    if (contrastIds.length) requestAnimationFrame(scrims)
    const root = els.get(frameId)
    if (root && root.parentNode !== document.body) document.body.appendChild(root)
    measure()
    if (pendingEdit && els.has(pendingEdit)) startEdit(pendingEdit)
  }

  // ---- Inline text editing ----------------------------------------------------------------

  function runsFrom(el: Node): N['text'] {
    const out: N['text'] = []
    const walk = (node: Node, marks: Record<string, string>, first: boolean) => {
      node.childNodes.forEach((c, i) => {
        if (c.nodeType === 3) {
          const text = c.textContent ?? ''
          if (text) out.push({ text, marks: { ...marks } })
          return
        }
        if (c.nodeType !== 1) return
        const e = c as Element
        let tag = e.tagName.toLowerCase()
        if (tag === 'br') {
          out.push({ text: '', br: true })
          return
        }
        if (tag === 'div' || tag === 'p') {
          // Chromium wraps new lines in blocks while editing.
          if (!(first && i === 0) && out.length) out.push({ text: '', br: true })
          walk(e, marks, false)
          return
        }
        if (tag === 'strike') tag = 's'
        const next = { ...marks }
        if (MARKS.includes(tag)) {
          next[tag] =
            tag === 'a' ? (e.getAttribute('href') ?? '') : tag === 'span' ? (e.getAttribute('style') ?? '') : ''
        }
        walk(e, next, false)
      })
    }
    walk(el, {}, true)
    // Merge neighbours with the same marks; drop a trailing line break.
    const merged: N['text'] = []
    for (const r of out) {
      const last = merged.at(-1)
      if (last && !last.br && !r.br && JSON.stringify(last.marks) === JSON.stringify(r.marks)) last.text += r.text
      else merged.push(r)
    }
    while (merged.at(-1)?.br) merged.pop()
    return merged
  }

  function startEdit(id: string) {
    const el = els.get(id) as HTMLElement | undefined
    if (!el || nodes.get(id)?.kind !== 'text') {
      // Not here yet (a text just inserted): start when its patch lands.
      pendingEdit = id
      return
    }
    pendingEdit = null
    endEdit()
    document.body.inert = false
    editing = id
    el.contentEditable = 'true'
    el.spellcheck = false
    el.focus()
    const range = document.createRange()
    range.selectNodeContents(el)
    const sel = getSelection()
    sel?.removeAllRanges()
    sel?.addRange(range)
  }

  function endEdit() {
    const id = editing
    if (!id) return
    editing = null
    document.body.inert = !live
    const el = els.get(id) as HTMLElement | undefined
    if (!el) return
    el.removeAttribute('contenteditable')
    post({ t: 'text', id, runs: runsFrom(el) })
    post({ t: 'editEnd', id })
    const n = nodes.get(id)
    if (n) renderRuns(el, n.text)
  }

  // Rich text (D-161). Marks are tags, which runsFrom reads back into runs.
  let keep: Range | null = null
  function format(cmd: string, value?: string) {
    const el = editing ? els.get(editing) : null
    if (!el) return
    if (keep) {
      ;(el as HTMLElement).focus()
      const sel = getSelection()
      sel?.removeAllRanges()
      sel?.addRange(keep)
      keep = null
    }
    document.execCommand('styleWithCSS', false, cmd === 'color' ? 'true' : 'false')
    if (cmd === 'strike') document.execCommand('strikeThrough')
    else if (cmd === 'link') {
      if (value) document.execCommand('createLink', false, value)
    } else if (cmd === 'color') {
      if (value) document.execCommand('foreColor', false, value)
    } else if (cmd === 'code') {
      const sel = getSelection()
      const at = sel?.anchorNode
      const code = (at?.nodeType === 1 ? (at as Element) : at?.parentElement)?.closest('code')
      if (code && el.contains(code)) code.replaceWith(...code.childNodes)
      else if (sel && !sel.isCollapsed) {
        const r = sel.getRangeAt(0)
        const c = document.createElement('code')
        c.appendChild(r.extractContents())
        r.insertNode(c)
      }
    } else document.execCommand(cmd)
    measure()
  }

  document.addEventListener('keydown', (e) => {
    if (!editing) return
    const mod = e.ctrlKey || e.metaKey
    const k = e.key.toLowerCase()
    if (mod && !e.altKey && (k === 'b' || k === 'i' || k === 'u' || k === 'e' || (e.shiftKey && k === 'x'))) {
      e.preventDefault()
      format(k === 'b' ? 'bold' : k === 'i' ? 'italic' : k === 'u' ? 'underline' : k === 'e' ? 'code' : 'strike')
      return
    }
    if (e.key === 'Escape') {
      e.preventDefault()
      endEdit()
    } else if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      document.execCommand('insertLineBreak')
    } else if (e.key === 'Enter' && e.shiftKey) {
      e.preventDefault()
      endEdit()
    }
  })
  document.addEventListener('input', () => measure())
  window.addEventListener('blur', () => {
    if (!keep) endEdit()
  })
  // Designs are pictures here: links and forms never navigate.
  document.addEventListener('click', (e) => e.preventDefault(), true)
  document.addEventListener('submit', (e) => e.preventDefault(), true)
  document.fonts?.addEventListener?.('loadingdone', () => measure())
  document.addEventListener('load', () => measure(), true)
  new ResizeObserver(() => measure()).observe(document.documentElement)

  window.addEventListener('message', (e) => {
    if (e.source !== host) return
    const m = e.data as { t: string; [k: string]: unknown }
    if (m.t === 'init') {
      frameId = m.frame as string
      // A crossfade still on its way carries older nodes: the whole frame arrives now instead.
      waiting = null
      if (inflight) inflight.done = true
      for (const id of [...els.keys()]) drop(id)
      apply(m.nodes as N[], [])
      const root = els.get(frameId)
      if (m.enter && root && !still())
        root.animate(
          [
            { opacity: 0, filter: 'blur(10px)', transform: 'scale(0.985)' },
            { opacity: 1, filter: 'blur(0)', transform: 'none' },
          ],
          { duration: 560, easing: 'cubic-bezier(0.16, 1, 0.3, 1)' },
        )
      hold()
    } else if (m.t === 'patch') {
      if (m.smooth && typeof document.startViewTransition === 'function' && editing === null) {
        waiting = [...(waiting ?? []), [m.put as N[], m.del as string[]]]
        if (!crossing) crossfade()
      } else {
        // What a crossfade still holds lands first, so changes keep their order.
        settle()
        apply(m.put as N[], m.del as string[])
        hold()
      }
    } else if (m.t === 'play') {
      playing = !!m.on
      if (at !== null) seek()
      else if (playing) {
        clearTimeout(holdTimer)
        for (const a of document.getAnimations()) a.play()
      } else hold()
    } else if (m.t === 'seek') {
      at = m.ms as number | null
      if (at !== null) seek()
      else {
        sought.clear()
        if (playing) for (const a of document.getAnimations()) a.play()
        else hold()
      }
    } else if (m.t === 'preview') {
      const el = els.get(m.id as string)
      const n = nodes.get(m.id as string)
      if (el && n) {
        const extra = m.style as [string, string][] | null
        const merged = new Map(n.style)
        for (const [k, v] of extra ?? []) merged.set(k, v)
        el.setAttribute('style', styleText([...merged]))
        measure()
      }
    } else if (m.t === 'computed') {
      const el = els.get(m.id as string)
      if (el) {
        const cs = getComputedStyle(el)
        const values: Record<string, string> = {}
        for (const p of m.props as string[]) values[p] = cs.getPropertyValue(p)
        post({ t: 'computed', id: m.id, values })
      }
    } else if (m.t === 'live') {
      live = !!m.on
      document.documentElement.toggleAttribute('data-b-live', live)
      // Live controls take focus and input; otherwise the design stays a picture.
      if (!editing) document.body.inert = !live
    } else if (m.t === 'materials') {
      let tag = document.getElementById('b-mat')
      if (!tag) {
        tag = document.createElement('style')
        tag.id = 'b-mat'
        document.head.appendChild(tag)
      }
      if (tag.textContent !== m.css) tag.textContent = m.css as string
      let host = document.getElementById('b-mat-defs')
      if (!host) {
        host = document.createElement('div')
        host.id = 'b-mat-defs'
        host.setAttribute('aria-hidden', 'true')
        host.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden'
        document.documentElement.appendChild(host)
      }
      if (host.innerHTML !== m.defs) host.innerHTML = m.defs as string
      contrastIds = (m.contrast as string[]) ?? []
      scrims()
    } else if (m.t === 'shaderFrame') {
      // Each playing shader layer gets a canvas behind its content; the still stays underneath.
      if (m.stop) {
        for (const c of document.querySelectorAll('canvas[data-b-shader]')) c.remove()
        for (const e of document.querySelectorAll('[data-b-shaderhost]')) e.removeAttribute('data-b-shaderhost')
      }
      for (const f of (m.frames as { id: string; bitmap: ImageBitmap }[]) ?? []) {
        const el = els.get(f.id) as HTMLElement | undefined
        if (!el) {
          f.bitmap.close()
          continue
        }
        let cv = el.querySelector(':scope > canvas[data-b-shader]') as HTMLCanvasElement | null
        if (!cv) {
          cv = document.createElement('canvas')
          cv.setAttribute('data-b-shader', '')
          cv.setAttribute('aria-hidden', 'true')
          el.setAttribute('data-b-shaderhost', getComputedStyle(el).position === 'static' ? 'static' : '')
          el.prepend(cv)
        }
        if (cv.width !== f.bitmap.width) cv.width = f.bitmap.width
        if (cv.height !== f.bitmap.height) cv.height = f.bitmap.height
        const ctx = cv.getContext('bitmaprenderer')
        if (ctx) ctx.transferFromImageBitmap(f.bitmap)
        else f.bitmap.close()
      }
    } else if (m.t === 'tokens') {
      // The project's design tokens as custom properties.
      let tag = document.getElementById('b-tokens')
      if (!tag) {
        tag = document.createElement('style')
        tag.id = 'b-tokens'
        document.head.appendChild(tag)
      }
      if (tag.textContent !== m.css) {
        tag.textContent = m.css as string
        measure()
        hold()
      }
    } else if (m.t === 'fonts') {
      // Faces arrive as bytes: the frame itself never fetches anything.
      const list = m.faces as { family: string; weight: string; style: string; data: ArrayBuffer }[]
      void Promise.allSettled(
        list.map((f) => {
          const ff = new FontFace(f.family, f.data, { weight: f.weight, style: f.style })
          return ff.load().then((loaded) => document.fonts.add(loaded))
        }),
      ).then(() => {
        if (list.length) measure()
      })
    } else if (m.t === 'format') format(m.cmd as string, m.value as string | undefined)
    else if (m.t === 'keep') {
      const sel = getSelection()
      keep = sel?.rangeCount ? sel.getRangeAt(0).cloneRange() : null
    } else if (m.t === 'edit') {
      settle()
      startEdit(m.id as string)
    } else if (m.t === 'endEdit') {
      pendingEdit = null
      endEdit()
    }
  })
  // A design on the canvas is a picture: nothing in it takes focus until a text is edited.
  document.body.inert = true

  // Still frames (D-160): unselected frames let motion settle for a second, then hold it, so a
  // canvas full of animated frames costs nothing while idle. Selecting a frame plays it.
  let playing = false
  // An agent's changes crossfade in (D-225): one view transition at a time; what arrives during
  // one waits and lands with the next, so a stream of writes reads as the frame building.
  let crossing = false
  let waiting: [N[], string[]][] | null = null
  // The batch a running transition applies on its next frame; `done` once it has landed (or
  // was dropped), so nothing lands twice or out of order.
  let inflight: { batch: [N[], string[]][]; done: boolean } | null = null
  const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches
  function land(job: { batch: [N[], string[]][]; done: boolean }) {
    if (job.done) return
    job.done = true
    for (const [put, del] of job.batch) apply(put, del)
  }
  /** Lands every agent change still waiting on a crossfade, at once. */
  function settle() {
    if (inflight) land(inflight)
    for (const [put, del] of waiting ?? []) apply(put, del)
    waiting = null
  }
  function crossfade() {
    const batch = waiting
    waiting = null
    if (!batch) return
    crossing = true
    const job = { batch, done: false }
    inflight = job
    const vt = document.startViewTransition(() => land(job))
    vt.finished.finally(() => {
      if (inflight === job) inflight = null
      crossing = false
      if (waiting) crossfade()
      else hold()
    })
  }

  /** The moment the timeline shows, and the animations it has moved: a finished one is no longer listed. */
  let at: number | null = null
  const sought = new Set<Animation>()
  function seek() {
    clearTimeout(holdTimer)
    for (const a of document.getAnimations()) if (a instanceof CSSAnimation) sought.add(a)
    for (const a of sought) {
      if (a.playState === 'idle') {
        sought.delete(a)
        continue
      }
      a.pause()
      a.currentTime = at
    }
  }

  let holdTimer = 0
  function hold() {
    clearTimeout(holdTimer)
    if (at !== null) return seek()
    if (playing) return
    holdTimer = window.setTimeout(() => {
      if (playing || crossing) return
      for (const a of document.getAnimations()) a.pause()
      for (const v of document.querySelectorAll('video,audio')) (v as HTMLMediaElement).pause()
    }, 1000)
  }
  post({ t: 'ready' })
}

/** The live frame only: how an agent's change crossfades in (D-225). Not in renders or exports. */
const LIVE_CSS = [
  '::view-transition-old(root){animation:b-out 300ms cubic-bezier(0.4,0,1,1) both}',
  '::view-transition-new(root){animation:b-in 460ms cubic-bezier(0.16,1,0.3,1) both}',
  '@keyframes b-out{to{opacity:0;filter:blur(3px)}}',
  '@keyframes b-in{from{opacity:0;filter:blur(6px)}}',
  '@keyframes b-fade{from{opacity:0}}',
  '@media (prefers-reduced-motion:reduce){::view-transition-old(root){animation:none}::view-transition-new(root){animation:b-fade 180ms ease-out both}}',
].join('')

export const BASE_CSS = [
  'html,body{margin:0;padding:0;height:100%;overflow:hidden;-webkit-font-smoothing:antialiased}',
  'body{font-family:Inter,system-ui,sans-serif;font-optical-sizing:auto}',
  '[data-b-frame]{position:relative;box-sizing:border-box;min-height:100%;overflow:hidden;container-type:inline-size}',
  '[data-b-hidden]{display:none!important}',
  '[data-b-shaderhost]{isolation:isolate}',
  '[data-b-shaderhost="static"]{position:relative}',
  'canvas[data-b-shader]{position:absolute;inset:0;width:100%;height:100%;z-index:-1;border-radius:inherit;pointer-events:none}',
  '[contenteditable]{outline:none;cursor:text}',
  'a{cursor:default}',
].join('')

/**
 * The frame document. The CSP blocks everything but the runtime itself, inline styles and
 * data:/beryl-asset: images and fonts (BUILD §10: frames reach nothing outside).
 */
export function frameSrcdoc(): string {
  const csp =
    "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob: beryl-asset:; font-src data: beryl-asset:; media-src data: beryl-asset:"
  return `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${csp}"><style>${BASE_CSS}${LIVE_CSS}</style></head><body><script>(${frameRuntime.toString()})()</script></body></html>`
}
