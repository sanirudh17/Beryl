// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The component engine for the browser preview: a port of the pure parts of Rust's
 * `components.rs` (D-158). Resolve the main for an instance's values, reconcile an instance
 * against it keeping its overrides, materialize a new one, capture overrides as deltas, and the
 * states as CSS. The desktop app never runs this; Rust does.
 */

import type {
  Component_Serialize as Component,
  Delta_Serialize as Delta,
  PropDef_Serialize as PropDef,
} from '../bindings'
import type { NodeData } from '../doc/types'

export type { Component, Delta, PropDef }

export const STATES = [
  'hover',
  'focus',
  'pressed',
  'disabled',
  'loading',
  'empty',
  'error',
  'checked',
  'selected',
  'open',
]
export const BEHAVIOURS = ['button', 'switch', 'checkbox', 'slider', 'tabs', 'textfield', 'select', 'dialog'] as const

export const PLACEMENT = new Set([
  'position',
  'left',
  'top',
  'right',
  'bottom',
  'inset',
  'margin',
  'margin-top',
  'margin-right',
  'margin-bottom',
  'margin-left',
  'grid-area',
  'grid-column',
  'grid-row',
  'order',
  'flex',
  'flex-grow',
  'flex-shrink',
  'flex-basis',
  'align-self',
  'justify-self',
  'z-index',
  'translate',
  'rotate',
])

/** Absolute offsets a new instance never copies from its main. */
const OFFSETS = new Set(['left', 'top', 'right', 'bottom', 'inset', 'z-index'])

export const link = (n: NodeData | undefined, k: string) => n?.link?.find(([name]) => name === k)?.[1]

export function setLink(n: NodeData, k: string, v: string | null | undefined) {
  const l = (n.link ?? []).filter(([name]) => name !== k)
  if (v != null) l.push([k, v])
  n.link = l.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
}

export const instanceValues = (root: NodeData): [string, string][] =>
  (root.link ?? []).filter(([k]) => k.startsWith('prop:')).map(([k, v]) => [k.slice(5), v])

export const overrides = (n: NodeData): string[] => (link(n, 'ov') ?? '').split(',').filter(Boolean)

export function addOverrides(n: NodeData, fields: string[]): string | null {
  const cur = overrides(n)
  const before = cur.length
  for (const f of fields) if (!cur.includes(f)) cur.push(f)
  return cur.length === before ? null : cur.sort().join(',')
}

const setDecl = (style: [string, string][], k: string, v: string) => {
  const i = style.findIndex(([n]) => n === k)
  if (i >= 0) style[i] = [k, v]
  else style.push([k, v])
}

const textRuns = (t: string) => [{ text: t, marks: {} }] as NodeData['text']
export const textOf = (n: NodeData) => n.text.map((r) => r.text).join('')

export const value = (p: PropDef, values: [string, string][]) => values.find(([k]) => k === p.name)?.[1] ?? p.default

/** The CSS variable a number or colour property sets on the instance (D-257): "Dot size" is --dot-size. */
export const cssVar = (name: string) =>
  `--${name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/-$/, '')}`

/** A number property's min, max, step and unit. */
export function range(p: PropDef): { min: number; max: number; step: number; unit: string } {
  const n = (i: number, or: number) => {
    const v = Number.parseFloat(p.options[i] ?? '')
    return Number.isFinite(v) ? v : or
  }
  return { min: n(0, 0), max: n(1, 100), step: n(2, 1), unit: p.options[3]?.trim() ?? '' }
}

/** What that variable is set to. */
export function dialCss(p: PropDef, v: string): string {
  if (p.kind !== 'number') return v
  const { min, max, unit } = range(p)
  const n = Number.parseFloat(v)
  return `${Math.max(min, Math.min(max, Number.isFinite(n) ? n : min))}${unit}`
}

function applyDelta(n: NodeData, d: Delta) {
  for (const [k, v] of d.styles) {
    if (!v) n.style = n.style.filter(([name]) => name !== k)
    else setDecl(n.style, k, v)
  }
  if (d.text != null) n.text = textRuns(d.text)
  if (d.hidden != null) n.hidden = d.hidden
}

export function resolve(main: NodeData[], c: Component, values: [string, string][]): NodeData[] {
  const nodes = structuredClone(main)
  const at = new Map(nodes.map((n, i) => [n.id, i]))
  for (const v of c.variants) {
    const ok = v.when.every(([k, want]) => {
      const p = c.props.find((p) => p.name === k)
      return p && value(p, values) === want
    })
    if (ok) for (const d of v.deltas) if (at.has(d.node)) applyDelta(nodes[at.get(d.node) as number] as NodeData, d)
  }
  for (const p of c.props) {
    const v = value(p, values)
    if (p.kind === 'number' || p.kind === 'color') {
      if (nodes[0]) setDecl(nodes[0].style, cssVar(p.name), dialCss(p, v))
      continue
    }
    for (const t of p.targets) {
      const i = at.get(t)
      if (i == null) continue
      const n = nodes[i] as NodeData
      if (p.kind === 'boolean' && v === 'false') n.hidden = true
      if (p.kind === 'text' && v) n.text = textRuns(v)
    }
  }
  return nodes
}

export function swapIn(nodes: NodeData[], target: string, withNodes: NodeData[]): NodeData[] {
  const t = nodes.find((n) => n.id === target)
  const root = withNodes[0]
  if (!t || !root) return nodes
  const drop = subtreeIds(nodes, target)
  const rename = (id: string) => (id === root.id ? target : `${target}~${id}`)
  const out: NodeData[] = []
  for (const n of nodes) {
    if (n.id === target) {
      for (const w of withNodes) {
        const c = structuredClone(w)
        c.id = rename(w.id)
        if (w.id === root.id) {
          c.parent = t.parent
          c.order = t.order
          c.name = t.name ?? c.name
        } else c.parent = w.parent ? rename(w.parent) : null
        setLink(c, 'component', null)
        out.push(c)
      }
    } else if (!drop.has(n.id)) out.push(n)
  }
  return out
}

export function subtreeIds(nodes: NodeData[], id: string): Set<string> {
  const set = new Set([id])
  for (const n of nodes) if (n.parent && set.has(n.parent)) set.add(n.id)
  return set
}

const strip = (n: NodeData) => {
  n.link = (n.link ?? []).filter(
    ([k]) => !['component', 'instance', 'src', 'ov', 'behaviour', 'state'].includes(k) && !k.startsWith('prop:'),
  )
}

function keep(field: string, from: NodeData, into: NodeData) {
  if (field === 'text') into.text = from.text
  else if (field === 'name') into.name = from.name
  else if (field === 'hidden') into.hidden = from.hidden
  else if (field === 'role') into.role = from.role
  else if (field.startsWith('style:')) {
    const k = field.slice(6)
    const v = from.style.find(([n]) => n === k)
    if (v) setDecl(into.style, k, v[1])
    else into.style = into.style.filter(([n]) => n !== k)
  } else if (field.startsWith('attr:')) {
    const k = field.slice(5)
    into.attrs = into.attrs.filter(([n]) => n !== k)
    const a = from.attrs.find(([n]) => n === k)
    if (a) into.attrs.push(a)
  }
}

export interface Plan {
  put: NodeData[]
  del: string[]
}

export function reconcile(c: Component, inst: NodeData[], resolved: NodeData[], fresh: () => string): Plan {
  const plan: Plan = { put: [], del: [] }
  const iroot = inst[0]
  const mroot = resolved[0]
  if (!iroot || !mroot) return plan
  const instIds = new Set(inst.map((n) => n.id))
  const slotContent = new Set<string>()
  for (const n of inst.slice(1))
    if (
      n.parent &&
      instIds.has(n.parent) &&
      (slotContent.has(n.parent) ||
        link(
          inst.find((x) => x.id === n.parent),
          'slot',
        ))
    )
      slotContent.add(n.id)
  const bySrc = new Map<string, NodeData>()
  for (const n of inst.slice(1)) {
    const s = link(n, 'src')
    if (s && !slotContent.has(n.id)) bySrc.set(s, n)
  }
  const mainSlot = new Set<string>()
  for (const m of resolved.slice(1))
    if (
      m.parent &&
      (mainSlot.has(m.parent) ||
        link(
          resolved.find((x) => x.id === m.parent),
          'slot',
        ))
    )
      mainSlot.add(m.id)
  const map = new Map<string, string>()
  const wanted = new Set<string>()
  for (const m of resolved) {
    const isRoot = m.id === mroot.id
    if (!isRoot && mainSlot.has(m.id)) continue
    const existing = isRoot ? iroot : bySrc.get(m.id)
    const id = existing?.id ?? fresh()
    let parent: string | null
    if (isRoot) parent = iroot.parent
    else {
      const p = m.parent ? map.get(m.parent) : undefined
      if (!p) continue
      parent = p
    }
    const d = structuredClone(m)
    d.id = id
    d.parent = parent
    d.root = iroot.root
    strip(d)
    if (isRoot) {
      d.order = iroot.order
      d.kind = iroot.kind
      setLink(d, 'instance', c.id)
      setLink(d, 'behaviour', c.behaviour)
      for (const [k, v] of iroot.link ?? []) if (k.startsWith('prop:') || k === 'state') setLink(d, k, v)
      d.style = d.style.filter(([k]) => !PLACEMENT.has(k))
      for (const [k, v] of iroot.style) if (PLACEMENT.has(k)) setDecl(d.style, k, v)
      d.name = iroot.name ?? d.name
    } else setLink(d, 'src', m.id)
    if (existing) {
      d.locked = existing.locked
      for (const f of overrides(existing)) keep(f, existing, d)
      setLink(d, 'ov', link(existing, 'ov'))
      if (JSON.stringify(existing) !== JSON.stringify(d)) plan.put.push(d)
    } else plan.put.push(d)
    map.set(m.id, id)
    wanted.add(m.id)
  }
  const gone = new Set<string>()
  for (const n of inst.slice(1)) {
    const s = link(n, 'src')
    if (!slotContent.has(n.id) && s && !wanted.has(s)) gone.add(n.id)
  }
  for (const n of inst.slice(1)) if (n.parent && gone.has(n.parent)) gone.add(n.id)
  plan.del = [...gone]
  return plan
}

export function materialize(
  c: Component,
  resolved: NodeData[],
  parent: string,
  frame: string,
  order: string,
  values: [string, string][],
  fresh: () => string,
): NodeData[] {
  const mroot = resolved[0]
  if (!mroot) return []
  const map = new Map<string, string>()
  const out: NodeData[] = []
  for (const m of resolved) {
    const id = fresh()
    const d = structuredClone(m)
    d.id = id
    d.root = frame
    strip(d)
    if (m.id === mroot.id) {
      d.parent = parent
      d.order = order
      setLink(d, 'instance', c.id)
      setLink(d, 'behaviour', c.behaviour)
      for (const [k, v] of values) setLink(d, `prop:${k}`, v)
      d.style = d.style.filter(([k]) => !OFFSETS.has(k))
    } else {
      const p = m.parent ? map.get(m.parent) : undefined
      if (!p) continue
      d.parent = p
      setLink(d, 'src', m.id)
    }
    map.set(m.id, id)
    out.push(d)
  }
  return out
}

/** An instance's overrides as deltas on the main (states keep styles only). */
export function capture(main: string, inst: NodeData[], stylesOnly: boolean): Delta[] {
  const out: Delta[] = []
  inst.forEach((n, i) => {
    const node = i === 0 ? main : link(n, 'src')
    if (!node) return
    const d: Delta = { node, styles: [], text: null, hidden: null }
    for (const f of overrides(n)) {
      if (f.startsWith('style:')) {
        const k = f.slice(6)
        if (i === 0 && PLACEMENT.has(k)) continue
        d.styles.push([k, n.style.find(([name]) => name === k)?.[1] ?? ''])
      } else if (!stylesOnly && f === 'text') d.text = textOf(n)
      else if (!stylesOnly && f === 'hidden') d.hidden = n.hidden
    }
    if (d.styles.length || d.text != null || d.hidden != null) out.push(d)
  })
  return out
}

export function mergeDeltas(into: Delta[], add: Delta[]) {
  for (const d of add) {
    const x = into.find((x) => x.node === d.node)
    if (!x) {
      into.push(d)
      continue
    }
    for (const [k, v] of d.styles) {
      x.styles = x.styles.filter(([n]) => n !== k)
      x.styles.push([k, v])
    }
    if (d.text != null) x.text = d.text
    if (d.hidden != null) x.hidden = d.hidden
  }
}

const PSEUDO: Record<string, string> = { hover: ':hover', focus: ':focus-visible', pressed: ':active' }
const SAFE = /^[^;{}<>\\]*$/

/** Component states as CSS, like Rust's `states_css`. */
export function statesCss(components: Component[]): string {
  let out = ''
  for (const c of components)
    for (const s of c.states) {
      const root = `[data-b-instance="${c.id}"]`
      const conds = [`${root}[data-b-state="${s.state}"]`]
      const p = PSEUDO[s.state]
      if (p) conds.unshift(`${root}${p}`)
      if (s.state === 'focus') conds.push(`${root}:focus-within`)
      for (const d of s.deltas) {
        const decls = d.styles
          .filter(([k, v]) => v && SAFE.test(k) && SAFE.test(v))
          .map(([k, v]) => `${k}:${v} !important`)
        if (!decls.length) continue
        const sel = conds.map((c0) => (d.node === c.main ? c0 : `${c0} [data-b-src="${d.node}"]`))
        out += `${sel.join(',')}{${decls.join(';')}}`
      }
    }
  return out
}
