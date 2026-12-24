// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Components as the views use them (BUILD §11 Components, step 10; D-158): make a main, place
 * and edit instances, properties, variants, states and behaviours, and libraries. The desktop app
 * calls Rust; the browser preview runs `componentEngine` over its in-memory pages, so tests and
 * screenshots see the same behaviour.
 */

import {
  type Component_Serialize as Component,
  type ComponentCodeSync,
  commands,
  type Library_Serialize as Library,
  type LibraryUpdate,
  type SlotInfo,
  type VariantMatrixResult,
} from '../bindings'
import { previewPages } from '../doc/preview'
import type { NodeData, Op, OpsResult } from '../doc/types'
import { inTauri } from '../state/settings'
import {
  addOverrides,
  capture,
  cssVar,
  dialCss,
  instanceValues,
  link,
  materialize,
  mergeDeltas,
  range,
  reconcile,
  resolve,
  STATES,
  setLink,
  swapIn,
  value,
} from './componentEngine'

export type { Component, ComponentCodeSync, Library, LibraryUpdate, SlotInfo, VariantMatrixResult }

// ---------- the preview's engine ----------

const comps = new Map<string, Component>()
/** The main's layers as last synced, so a change (or an undo) is noticed once. */
const synced = new Map<string, string>()

export const previewComponentList = () => [...comps.values()].sort((a, b) => a.name.localeCompare(b.name))

const nodesOf = (pageId: string) => previewPages.nodes(pageId)

function mainTree(c: Component): NodeData[] {
  if (!previewPages.ids().includes(c.page)) return []
  const nodes = nodesOf(c.page)
  if (!nodes.has(c.main)) return []
  return previewPages.subtree(c.page, c.main).map((id) => nodes.get(id) as NodeData)
}

function resolved(c: Component, values: [string, string][], depth = 0): NodeData[] {
  let r = resolve(mainTree(c), c, values)
  if (depth > 4) return r
  for (const p of c.props.filter((p) => p.kind === 'swap')) {
    const v = value(p, values)
    const other = v && v !== c.id ? comps.get(v) : undefined
    if (!other) continue
    const w = resolved(other, [], depth + 1)
    for (const t of p.targets) r = swapIn(r, t, w)
  }
  return r
}

function ancestorLink(pageId: string, id: string, key: string): [string, string] | null {
  const nodes = nodesOf(pageId)
  let cur: string | null | undefined = id
  while (cur) {
    const n = nodes.get(cur)
    if (!n) break
    const v = link(n, key)
    if (v) return [cur, v]
    cur = n.parent
  }
  return null
}

function uses(cid: string, other: string, depth = 0): boolean {
  if (cid === other) return true
  const c = comps.get(cid)
  if (!c || depth > 8) return depth > 8
  return mainTree(c).some((n) => {
    const i = link(n, 'instance')
    return i ? uses(i, other, depth + 1) : false
  })
}

function instancesOf(cid: string): [string, string][] {
  const out: [string, string][] = []
  for (const pg of previewPages.ids())
    for (const n of nodesOf(pg).values()) if (link(n, 'instance') === cid) out.push([pg, n.id])
  return out
}

function syncInstance(pageId: string, root: string, c: Component) {
  const nodes = nodesOf(pageId)
  const inst = previewPages.subtree(pageId, root).map((id) => nodes.get(id) as NodeData)
  const r = inst[0]
  if (!r) return
  const res = resolved(c, instanceValues(r))
  if (!res.length) return
  const plan = reconcile(c, inst, res, previewPages.newId)
  if (!plan.put.length && !plan.del.length) return
  previewPages.change(pageId, (m) => {
    for (const n of plan.put) m.set(n.id, n)
    for (const d of plan.del) m.delete(d)
  })
}

let syncing = false
function syncComponent(cid: string, seen = new Set<string>()) {
  const c = comps.get(cid)
  if (!c || seen.has(cid)) return
  seen.add(cid)
  synced.set(cid, JSON.stringify(mainTree(c)))
  for (const [pg, root] of instancesOf(cid)) syncInstance(pg, root, c)
  // Mains that hold these instances changed in turn.
  for (const other of comps.values()) {
    if (seen.has(other.id)) continue
    const now = JSON.stringify(mainTree(other))
    if (synced.get(other.id) !== now) syncComponent(other.id, seen)
  }
}

function settled(pageId: string) {
  if (syncing) return
  syncing = true
  try {
    for (const c of [...comps.values()]) {
      if (c.page !== pageId) continue
      const now = JSON.stringify(mainTree(c))
      if (synced.get(c.id) !== now) syncComponent(c.id)
    }
  } finally {
    syncing = false
  }
}

previewPages.setHook({
  before(nodes: Map<string, NodeData>, ops: Op[]) {
    const marks: [string, string[]][] = []
    const inInstance = (id: string) => {
      const n = Map.prototype.get.call(nodes, id) as NodeData | undefined
      return !!n && (!!link(n, 'src') || !!link(n, 'instance'))
    }
    for (const op of ops) {
      let id = ''
      let fields: string[] = []
      if (op.op === 'set_styles') [id, fields] = [op.id, Object.keys(op.styles).map((k) => `style:${k}`)]
      else if (op.op === 'apply_token') [id, fields] = [op.id, [`style:${op.property}`]]
      else if (op.op === 'set_text') [id, fields] = [op.id, ['text']]
      else if (op.op === 'set_attributes') [id, fields] = [op.id, Object.keys(op.attributes).map((k) => `attr:${k}`)]
      else if (op.op === 'set_flags' && op.hidden != null) [id, fields] = [op.id, ['hidden']]
      else if (op.op === 'rename') [id, fields] = [op.id, ['name']]
      if (id && inInstance(id)) marks.push([id, fields])
    }
    const dups: [string, string][] = []
    for (const op of ops)
      if (op.op === 'duplicate') {
        const n = Map.prototype.get.call(nodes, op.id) as NodeData | undefined
        const cid = link(n, 'component')
        if (cid) dups.push([op.id, cid])
      }
    return { marks, dups }
  },
  after(nodes: Map<string, NodeData>, _ops: Op[], result: OpsResult, raw: unknown) {
    const { marks, dups } = raw as { marks: [string, string[]][]; dups: [string, string][] }
    for (const [id, fields] of marks) {
      const n = nodes.get(id)
      const ov = n && addOverrides(n, fields)
      if (n && ov) setLink(n, 'ov', ov)
    }
    for (const [main, cid] of dups)
      for (const [old, fresh] of result.idMap) {
        const n = nodes.get(fresh)
        if (!n) continue
        if (old === main) {
          setLink(n, 'component', null)
          setLink(n, 'instance', cid)
        } else if (link(n, 'src') == null) {
          const orig = Map.prototype.get.call(nodes, old) as NodeData | undefined
          if (orig && previewMainOf(orig, nodes) === cid) setLink(n, 'src', old)
        }
      }
  },
  settled,
})

function previewMainOf(n: NodeData, nodes: Map<string, NodeData>): string | null {
  let cur: NodeData | undefined = n
  while (cur) {
    const c = link(cur, 'component')
    if (c) return c
    cur = cur.parent ? (Map.prototype.get.call(nodes, cur.parent) as NodeData | undefined) : undefined
  }
  return null
}

const need = (cid: string) => {
  const c = comps.get(cid)
  if (!c) throw new Error(`no component ${cid}`)
  return c
}

function previewCheck(c: Component) {
  const ids = new Set(mainTree(c).map((n) => n.id))
  if (!c.name.trim()) throw new Error('a component needs a name')
  const names = new Set<string>()
  for (const p of c.props) {
    if (!p.name.trim()) throw new Error('a property needs a name')
    if (names.has(p.name.toLowerCase())) throw new Error(`two properties are called ${p.name}`)
    names.add(p.name.toLowerCase())
    if (p.kind === 'variant' && !p.options.includes(p.default))
      throw new Error(`${p.name}: the default ${p.default} is not one of its values`)
    if (p.kind === 'boolean' && !['true', 'false'].includes(p.default))
      throw new Error(`${p.name}: a boolean defaults to true or false`)
    if (p.kind === 'number' && range(p).min >= range(p).max)
      throw new Error(`${p.name}: the range needs a min below its max`)
    if (!['variant', 'number', 'color'].includes(p.kind) && !p.targets.length)
      throw new Error(`${p.name}: choose the layers it acts on`)
    for (const t of p.targets) if (!ids.has(t)) throw new Error(`${p.name}: ${t} is not a layer of the main component`)
  }
  for (const s of c.states) if (!STATES.includes(s.state)) throw new Error(`${s.state} is not a state`)
}

// ---------- the API ----------

export const componentsApi = {
  async create(project: string, page: string, node: string, name: string | null): Promise<Component> {
    if (inTauri) return commands.componentCreate(project, page, node, name)
    const n = nodesOf(page).get(node)
    if (!n) throw new Error(`no layer ${node}`)
    if (n.kind === 'frame') throw new Error('make a component from a layer inside a frame, not the frame')
    if (ancestorLink(page, node, 'component')) throw new Error(`${node} is already part of a main component`)
    if (ancestorLink(page, node, 'instance')) throw new Error(`${node} is in an instance; detach it first`)
    const id = `c${previewPages.newId()}`
    previewPages.change(page, (m) => {
      const x = m.get(node)
      if (x) setLink(x, 'component', id)
    })
    const c: Component = {
      id,
      name: name?.trim() || n.name || n.tag.replace(/^./, (s) => s.toUpperCase()),
      page,
      main: node,
      description: null,
      props: [],
      variants: [],
      states: [],
      behaviour: null,
      code: null,
      library: null,
      updated: Date.now(),
      by: 'user:local',
    }
    comps.set(id, c)
    synced.set(id, JSON.stringify(mainTree(c)))
    return c
  },
  async put(project: string, c: Component): Promise<Component> {
    if (inTauri) return commands.componentPut(project, c)
    const cur = need(c.id)
    const next = { ...c, page: cur.page, main: cur.main, library: cur.library, updated: Date.now() }
    previewCheck(next)
    comps.set(c.id, next)
    // The main shows its sliders and colours at their defaults.
    previewPages.change(next.page, (m) => {
      const x = m.get(next.main)
      if (!x) return
      const set = new Map(x.style)
      for (const p of [...cur.props, ...next.props])
        if (p.kind === 'number' || p.kind === 'color') {
          if (next.props.includes(p)) set.set(cssVar(p.name), dialCss(p, p.default))
          else set.delete(cssVar(p.name))
        }
      x.style = [...set]
    })
    syncComponent(c.id)
    return next
  },
  async remove(project: string, id: string) {
    if (inTauri) return commands.componentRemove(project, id)
    const c = comps.get(id)
    if (!c) return
    previewPages.change(c.page, (m) => {
      const x = m.get(c.main)
      if (x) setLink(x, 'component', null)
    })
    for (const [pg, root] of instancesOf(id)) await componentsApi.detach(project, pg, root)
    comps.delete(id)
  },
  async createInstance(
    project: string,
    page: string,
    parent: string,
    cid: string,
    index: number | null,
    values: [string, string][],
  ): Promise<string> {
    if (inTauri) return commands.instanceCreate(project, page, parent, cid, index, values)
    const c = need(cid)
    const host = ancestorLink(page, parent, 'component')
    if (host && uses(cid, host[1])) throw new Error(`${c.name} would contain itself`)
    const res = resolved(c, values)
    if (!res.length) throw new Error(`the main component of ${c.name} was deleted`)
    const nodes = nodesOf(page)
    const p = nodes.get(parent)
    if (!p) throw new Error(`no layer ${parent}`)
    const frame = p.kind === 'frame' ? p.id : (p.root ?? p.id)
    const sibs = previewPages.kids(page, parent).map((k) => k.id)
    const at = Math.min(index ?? sibs.length, sibs.length)
    const made = materialize(c, res, parent, frame, '', values, previewPages.newId)
    const root = made[0]?.id ?? ''
    sibs.splice(at, 0, root)
    previewPages.change(page, (m) => {
      for (const n of made) m.set(n.id, n)
      sibs.forEach((id, i) => {
        const x = m.get(id)
        if (x) x.order = `o${String(i).padStart(6, '0')}`
      })
    })
    previewPages.ids().forEach(settled)
    return root
  },
  async setProps(
    project: string,
    page: string,
    root: string,
    values: [string, string | null][],
    state: string | null,
  ): Promise<void> {
    if (inTauri) return commands.instanceProps(project, page, root, values, state).then(() => undefined)
    const n = nodesOf(page).get(root)
    const cid = link(n, 'instance')
    if (!n || !cid) throw new Error(`${root} is not an instance`)
    const c = need(cid)
    for (const [k, v] of values) {
      const p = c.props.find((p) => p.name === k)
      if (!p) throw new Error(`${c.name} has no property ${k}`)
      if (v != null && p.kind === 'variant' && !p.options.includes(v))
        throw new Error(`${k} is one of ${p.options.join(', ')}`)
    }
    if (state && state !== 'default' && !STATES.includes(state)) throw new Error(`${state} is not a state`)
    previewPages.change(page, (m) => {
      const x = m.get(root)
      if (!x) return
      for (const [k, v] of values) setLink(x, `prop:${k}`, v)
      if (state != null) setLink(x, 'state', state === 'default' ? null : state)
    })
    syncInstance(page, root, c)
  },
  async reset(project: string, page: string, root: string, only: string | null = null): Promise<void> {
    if (inTauri) return commands.instanceReset(project, page, root, only).then(() => undefined)
    const cid = link(nodesOf(page).get(root), 'instance')
    if (!cid) throw new Error(`${root} is not an instance`)
    const ids = only ? [only] : previewPages.subtree(page, root)
    previewPages.change(page, (m) => {
      for (const id of ids) {
        const x = m.get(id)
        if (x && link(x, 'ov')) setLink(x, 'ov', null)
      }
    })
    syncInstance(page, root, need(cid))
  },
  async detach(project: string, page: string, root: string): Promise<void> {
    if (inTauri) return commands.instanceDetach(project, page, root).then(() => undefined)
    const ids = previewPages.subtree(page, root)
    previewPages.change(page, (m) => {
      for (const id of ids) {
        const x = m.get(id)
        if (!x) continue
        x.link = (x.link ?? []).filter(
          ([k]) => !['instance', 'src', 'ov', 'state', 'behaviour'].includes(k) && !k.startsWith('prop:'),
        )
      }
    })
  },
  async swap(project: string, page: string, root: string, cid: string): Promise<void> {
    if (inTauri) return commands.instanceSwap(project, page, root, cid).then(() => undefined)
    const c = need(cid)
    const ids = previewPages.subtree(page, root)
    previewPages.change(page, (m) => {
      for (const id of ids) {
        const x = m.get(id)
        if (x) setLink(x, 'ov', null)
      }
      const r = m.get(root)
      if (!r) return
      r.link = (r.link ?? []).filter(([k]) => !k.startsWith('prop:') && k !== 'state')
      setLink(r, 'instance', cid)
      r.name = c.name
    })
    syncInstance(page, root, c)
  },
  /** Saves the instance's overrides as its variant (or as `state`). */
  async capture(project: string, page: string, root: string, state: string | null): Promise<Component> {
    if (inTauri) return commands.instanceCapture(project, page, root, state)
    const nodes = nodesOf(page)
    const inst = previewPages.subtree(page, root).map((id) => nodes.get(id) as NodeData)
    const r = inst[0]
    const cid = link(r, 'instance')
    if (!r || !cid) throw new Error(`${root} is not an instance`)
    const c = structuredClone(need(cid))
    const deltas = capture(c.main, inst, state != null)
    if (!deltas.length) throw new Error('the instance has no overrides to save')
    if (state) {
      const s = c.states.find((x) => x.state === state)
      if (s) mergeDeltas(s.deltas, deltas)
      else c.states.push({ state, deltas })
    } else {
      const values = instanceValues(r)
      const when = c.props
        .filter((p) => p.kind === 'variant')
        .map((p) => [p.name, value(p, values)] as [string, string])
      if (!when.length) throw new Error('add a variant property first')
      const v = c.variants.find((x) => JSON.stringify(x.when) === JSON.stringify(when))
      if (v) mergeDeltas(v.deltas, deltas)
      else c.variants.push({ when, deltas })
    }
    previewPages.change(page, (m) => {
      for (const n of inst) {
        const x = m.get(n.id)
        if (x && link(x, 'ov')) setLink(x, 'ov', null)
      }
    })
    return componentsApi.put(project, c)
  },
  async setSlot(project: string, page: string, layer: string, slot: string | null): Promise<SlotInfo[]> {
    if (inTauri) return commands.componentSetSlot(project, page, layer, slot)
    const clean = slot?.trim() || null
    previewPages.change(page, (m) => {
      const n = m.get(layer)
      if (n) setLink(n, 'slot', clean)
    })
    const host = ancestorLink(page, layer, 'component')
    if (host) syncComponent(host[1])
    return []
  },
  async pushOverrides(project: string, page: string, root: string): Promise<string[]> {
    if (inTauri) return commands.instancePushOverrides(project, page, root)
    const nodes = nodesOf(page)
    const inst = previewPages.subtree(page, root).map((id) => nodes.get(id) as NodeData)
    const r = inst[0]
    const cid = link(r, 'instance')
    if (!r || !cid) throw new Error(`${root} is not an instance`)
    const c = need(cid)
    const deltas = capture(c.main, inst, false)
    if (!deltas.length) throw new Error('the instance has no overrides to push to main')
    const updated: string[] = []
    previewPages.change(c.page, (m) => {
      for (const d of deltas) {
        const target = m.get(d.node)
        if (!target) continue
        for (const [k, v] of d.styles) {
          target.style = target.style.filter(([sk]) => sk !== k)
          if (v) target.style.push([k, v])
        }
        if (d.text != null) target.text = [{ text: d.text, marks: {} }] as NodeData['text']
        if (d.hidden != null) target.hidden = d.hidden
        updated.push(d.node)
      }
    })
    previewPages.change(page, (m) => {
      for (const n of inst) {
        const x = m.get(n.id)
        if (x && link(x, 'ov')) setLink(x, 'ov', null)
      }
    })
    syncComponent(cid)
    return updated
  },
  async variantMatrix(project: string, page: string, id: string): Promise<VariantMatrixResult> {
    if (inTauri) return commands.componentVariantMatrix(project, page, id)
    throw new Error('Variant matrix needs the desktop app.')
  },
  async syncCode(
    project: string,
    id: string,
    format: 'tailwind' | 'jsx' | 'html',
    path: string | null,
    write: boolean,
    overwrite = false,
  ): Promise<ComponentCodeSync> {
    if (inTauri) return commands.componentCodeSync(project, id, format, path, write, overwrite)
    throw new Error('Code sync needs the desktop app.')
  },
  async importFromRepo(project: string, page: string, name: string, frame: string | null = null): Promise<Component> {
    if (inTauri) return commands.componentImportFromRepo(project, page, name, frame)
    throw new Error('Importing repo components needs the desktop app.')
  },
  async publish(project: string) {
    if (inTauri) return commands.libraryPublish(project)
    return { path: 'library.json', version: 1, components: comps.size }
  },
  async subscribe(project: string, path: string): Promise<Library> {
    if (inTauri) return commands.librarySubscribe(project, path)
    throw new Error('Libraries need the desktop app.')
  },
  async updates(project: string): Promise<LibraryUpdate[]> {
    return inTauri ? commands.libraryUpdates(project) : []
  },
  async accept(project: string, id: string): Promise<Library> {
    if (inTauri) return commands.libraryAccept(project, id)
    throw new Error('Libraries need the desktop app.')
  },
}

/** The component a layer is the main of, or is an instance of. */
export function componentInfo(n: NodeData | undefined) {
  return { main: link(n, 'component') ?? null, instance: link(n, 'instance') ?? null }
}
