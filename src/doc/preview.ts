// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The browser-preview stand-in for the Rust engine (see backend.ts). It keeps one project in
 * memory, applies the ops the canvas sends, and answers with patches shaped like the engine's.
 * It is deliberately small: no CSS validation, no sanitizer, no claims, no persistence.
 */

import type { LibraryItem_Serialize } from '../bindings'
import type { BackupItem, DocBackend } from './backend'
import { seedPage } from './seed'
import type { DocPatch, NodeData, Op, OpsResult, Run } from './types'

interface PreviewProject {
  id: string
  name: string
  path: string
  pinned: boolean
  openedAt: number
  folder?: string | null
  archived?: boolean
}
/** Home-screen folders of this browser session (D-195). */
const folders: { id: string; name: string }[] = []
/** Projects of this browser session; the first holds the sample page. */
const projects = new Map<string, PreviewProject>([
  [
    'preview',
    {
      id: 'preview',
      name: 'Untitled project',
      path: 'preview://Untitled project',
      pinned: false,
      openedAt: Date.now(),
    },
  ],
])
/** Backups of this browser session (D-202); a deleted project's record is kept for Restore. */
const backups: { item: BackupItem; project: PreviewProject }[] = []
const backupOf = (p: PreviewProject, kind: BackupItem['kind']): BackupItem => ({
  file: `preview-backup://${p.name} ${Date.now()}-${++seq}.berylbackup`,
  projectId: p.id,
  name: p.name,
  path: p.path,
  kind,
  createdAt: Date.now(),
  size: 48_000,
  originalExists: kind !== 'deleted',
})
const versions = new Map<
  string,
  { id: string; kind: string; ts: number; label: string | null; page: string; nodes: Map<string, NodeData> }
>()

let seq = 0
const newId = () => {
  const a = 'abcdefghijklmnopqrstuvwxyz'
  let s = a[Math.floor(Math.random() * 26)] ?? 'a'
  for (let i = 0; i < 7; i++) s += `${a}0123456789`[Math.floor(Math.random() * 36)]
  return s
}
const orderKey = (i: number) => `o${String(i).padStart(6, '0')}`

interface PageState {
  nodes: Map<string, NodeData>
  /** Earlier versions of the node map; maps are never mutated once kept, so these are cheap. */
  undo: Map<string, NodeData>[]
  redo: Map<string, NodeData>[]
}

/**
 * A copy of the page's node map that copies a node only when a change first reads it, so an
 * edit costs what it touches, not the size of the page.
 */
class Draft extends Map<string, NodeData> {
  touched = new Set<string>()
  /** Once kept as the page's state, reads stop copying. */
  sealed = false
  get(id: string): NodeData | undefined {
    const v = super.get(id)
    if (v && !this.sealed && !this.touched.has(id)) {
      const c = structuredClone(v)
      super.set(id, c)
      this.touched.add(id)
      return c
    }
    return v
  }
  set(id: string, v: NodeData): this {
    this.touched?.add(id)
    return super.set(id, v)
  }
  delete(id: string): boolean {
    this.touched.add(id)
    return super.delete(id)
  }
}

const pages = new Map<string, { project: string; name: string; order: string; state: PageState }>()
const listeners = new Map<number, { page: string; fn: (p: DocPatch) => void }>()

function page(id: string): PageState {
  const p = pages.get(id)
  if (!p) throw new Error(`no page ${id}`)
  return p.state
}

function ensureFirstPage() {
  if (pages.size) return
  pages.set('page1', {
    project: 'preview',
    name: 'Page 1',
    order: 'V',
    state: { nodes: seedPage(newId), undo: [], redo: [] },
  })
}

const info = (p: PreviewProject) => ({ id: p.id, name: p.name, path: p.path })

const kids = (s: PageState, parent: string | null) =>
  [...s.nodes.values()].filter((n) => (n.parent ?? null) === parent).sort((a, b) => (a.order < b.order ? -1 : 1))

function subtree(s: PageState, id: string): string[] {
  const out = [id]
  for (const c of kids(s, id)) out.push(...subtree(s, c.id))
  return out
}

/** Diffs two node maps into a patch, looking only at `ids` when given. */
function diff(
  page: string,
  before: Map<string, NodeData>,
  after: Map<string, NodeData>,
  ids?: Iterable<string>,
): DocPatch {
  const put: NodeData[] = []
  const del: string[] = []
  const frames = new Set<string>()
  const keys = ids ? new Set(ids) : new Set([...before.keys(), ...after.keys()])
  for (const id of keys) {
    const n = Map.prototype.get.call(after, id) as NodeData | undefined
    const b = Map.prototype.get.call(before, id) as NodeData | undefined
    if (n === b) continue
    if (n && (!b || JSON.stringify(b) !== JSON.stringify(n))) {
      put.push(n)
      if (n.root) frames.add(n.root)
    } else if (!n && b) {
      del.push(id)
      if (b.root) frames.add(b.root)
    }
  }
  return { page, put, del, frames: [...frames].map((frame) => ({ frame, rev: ++seq })) }
}

function emit(pageId: string, patch: DocPatch) {
  if (!patch.put.length && !patch.del.length) return
  for (const l of listeners.values()) if (l.page === pageId) l.fn(patch)
}

/** Runs a change against a copy; keeps it, records undo and broadcasts the difference. */
function change<T>(pageId: string, f: (nodes: Map<string, NodeData>) => T): T {
  const s = page(pageId)
  const before = s.nodes
  const next = new Draft(before)
  next.touched.clear()
  const out = f(next)
  const patch = diff(pageId, before, next, next.touched)
  if (patch.put.length || patch.del.length) {
    s.undo.push(before)
    if (s.undo.length > 200) s.undo.shift()
    s.redo = []
    next.sealed = true
    s.nodes = next
    emit(pageId, patch)
  }
  return out
}

function reorder(nodes: Map<string, NodeData>, parent: string, ids: string[]) {
  ids.forEach((id, i) => {
    const n = nodes.get(id)
    if (n) n.order = orderKey(i + 1)
  })
  void parent
}

function siblingsAfterInsert(nodes: Map<string, NodeData>, parent: string, ids: string[], position: unknown) {
  const s: PageState = { nodes, undo: [], redo: [] }
  const current = kids(s, parent)
    .map((n) => n.id)
    .filter((id) => !ids.includes(id))
  let at = current.length
  if (position === 'first') at = 0
  else if (position && typeof position === 'object') {
    const p = position as { before?: string; after?: string; index?: number }
    if (p.before) at = Math.max(0, current.indexOf(p.before))
    else if (p.after) at = current.indexOf(p.after) + 1
    else if (typeof p.index === 'number') at = Math.min(current.length, p.index)
  }
  current.splice(at, 0, ...ids)
  reorder(nodes, parent, current)
}

// ---- HTML → nodes (DOMParser; the engine's sanitizer does this for real) --------------------

const MARKS = new Set(['a', 'strong', 'b', 'em', 'i', 'u', 's', 'mark', 'small', 'sub', 'sup', 'code', 'span'])

function inlineOnly(el: Element): boolean {
  for (const c of el.childNodes) {
    if (c.nodeType === 3) continue
    if (c.nodeType !== 1) continue
    const e = c as Element
    const t = e.tagName.toLowerCase()
    if (t === 'br') continue
    if (!MARKS.has(t) || e.hasAttribute('data-b-id') || !inlineOnly(e)) return false
  }
  return true
}

function runsOf(el: Element, marks: Record<string, string> = {}): Run[] {
  const out: Run[] = []
  for (const c of el.childNodes) {
    if (c.nodeType === 3) {
      const text = (c.textContent ?? '').replace(/\s+/g, ' ')
      if (text) out.push({ text, marks: { ...marks } })
    } else if (c.nodeType === 1) {
      const e = c as Element
      const t = e.tagName.toLowerCase()
      if (t === 'br') out.push({ text: '', br: true })
      else
        out.push(
          ...runsOf(e, {
            ...marks,
            [t]: t === 'span' ? (e.getAttribute('style') ?? '') : (e.getAttribute('href') ?? ''),
          }),
        )
    }
  }
  return out
}

export function parseStyle(s: string | null): [string, string][] {
  if (!s) return []
  return s
    .split(';')
    .map((d) => d.trim())
    .filter(Boolean)
    .map((d) => {
      const i = d.indexOf(':')
      return [d.slice(0, i).trim().toLowerCase(), d.slice(i + 1).trim()] as [string, string]
    })
    .filter(([k, v]) => k && v)
}

function build(el: Element, parent: string, root: string, order: string, id: () => string, out: NodeData[]) {
  const tag = el.tagName.toLowerCase()
  const base = {
    id: id(),
    tag,
    parent,
    root,
    order,
    name: el.getAttribute('data-b-name'),
    role: null,
    attrs: [...el.attributes]
      .filter((a) => !['style', 'class', 'data-b-id', 'data-b-name'].includes(a.name))
      .map((a) => [a.name, a.value] as [string, string]),
    style: parseStyle(el.getAttribute('style')),
    text: [] as Run[],
    svg: null as string | null,
    hidden: false,
    locked: false,
    frame: null,
    mat: [],
    link: [],
  }
  if (tag === 'svg') {
    out.push({ ...base, kind: 'svg', svg: el.outerHTML })
    return
  }
  if (el.childNodes.length && inlineOnly(el) && el.textContent?.trim()) {
    out.push({ ...base, kind: 'text', text: runsOf(el) })
    return
  }
  out.push({ ...base, kind: 'el' })
  let i = 0
  for (const c of el.childNodes) {
    if (c.nodeType === 1) build(c as Element, base.id, root, orderKey(++i), id, out)
    else if (c.nodeType === 3 && c.textContent?.trim()) {
      out.push({
        ...base,
        id: id(),
        kind: 'text',
        tag: '#text',
        parent: base.id,
        order: orderKey(++i),
        name: null,
        attrs: [],
        style: [],
        text: [{ text: c.textContent.trim(), marks: {} }],
      })
    }
  }
}

export function htmlToNodes(html: string, parent: string, root: string, id: () => string = newId): NodeData[] {
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html')
  const out: NodeData[] = []
  let i = 0
  for (const c of doc.body.children) build(c, parent, root, orderKey(++i), id, out)
  return out
}

// ---- Ops ------------------------------------------------------------------------------------

function applyOp(nodes: Map<string, NodeData>, op: Op, root: string, result: OpsResult) {
  const need = (id: string) => {
    const n = nodes.get(id)
    if (!n) throw new Error(`no layer ${id}`)
    return n
  }
  const s: PageState = { nodes, undo: [], redo: [] }
  switch (op.op) {
    case 'set_styles': {
      const n = need(op.id)
      const style = new Map(n.style)
      for (const [k, v] of Object.entries(op.styles)) {
        if (v == null || v === '') style.delete(k)
        else style.set(k, v)
      }
      n.style = [...style]
      result.changed.push(n.id)
      break
    }
    case 'set_text': {
      const n = need(op.id)
      n.text = op.runs ?? [{ text: op.text ?? '', marks: {} }]
      result.changed.push(n.id)
      break
    }
    case 'set_attributes': {
      const n = need(op.id)
      const attrs = new Map(n.attrs)
      for (const [k, v] of Object.entries(op.attributes)) v == null ? attrs.delete(k) : attrs.set(k, v)
      n.attrs = [...attrs]
      break
    }
    case 'insert_html': {
      const made = htmlToNodes(op.html, op.parent, root)
      for (const n of made) nodes.set(n.id, n)
      const top = made.filter((n) => n.parent === op.parent).map((n) => n.id)
      siblingsAfterInsert(nodes, op.parent, top, op.position)
      result.created.push(...made.map((n) => n.id))
      break
    }
    case 'move': {
      const n = need(op.id)
      if (n.parent) siblingsAfterInsert(nodes, n.parent, [n.id], op.position)
      break
    }
    case 'reparent': {
      const n = need(op.id)
      if (subtree(s, n.id).includes(op.parent)) throw new Error('a layer cannot go inside itself')
      n.parent = op.parent
      siblingsAfterInsert(nodes, op.parent, [n.id], op.position)
      break
    }
    case 'duplicate': {
      const src = need(op.id)
      const map = new Map<string, string>()
      for (const id of subtree(s, src.id)) map.set(id, newId())
      for (const id of subtree(s, src.id)) {
        const n = structuredClone(need(id))
        n.id = map.get(id) ?? n.id
        if (n.parent && map.has(n.parent)) n.parent = map.get(n.parent) ?? n.parent
        nodes.set(n.id, n)
      }
      const copy = map.get(src.id) ?? ''
      if (src.parent) siblingsAfterInsert(nodes, src.parent, [copy], op.position ?? { after: src.id })
      result.idMap.push(...map)
      result.created.push(...map.values())
      break
    }
    case 'delete':
      for (const id of op.ids) for (const d of subtree(s, id)) nodes.delete(d)
      result.deleted.push(...op.ids)
      break
    case 'rename':
      need(op.id).name = op.name ?? null
      break
    case 'set_role':
      need(op.id).role = op.role ?? null
      break
    case 'set_flags': {
      const n = need(op.id)
      if (op.hidden != null) n.hidden = op.hidden
      if (op.locked != null) n.locked = op.locked
      break
    }
    case 'apply_token': {
      const n = need(op.id)
      const style = new Map(n.style)
      style.set(op.property, `var(--${op.token.replace(/^--/, '')})`)
      n.style = [...style]
      break
    }
    case 'set_link': {
      for (const id of op.ids) {
        const n = need(id)
        const link = new Map(n.link ?? [])
        for (const [k, v] of Object.entries(op.link)) {
          if (
            ![
              'screen',
              'theme',
              'taste',
              'slot',
              'go',
              'go-anim',
              'go-ms',
              'approval',
              'mirrors',
              'device',
              'screen-state',
            ].includes(k) &&
            !/^bp-\d+$/.test(k)
          )
            throw new Error(`"${k}" is not a link`)
          // Any mode's id (D-246); Rust checks that the project has it.
          if (k === 'theme' && v && !/^[a-z0-9][a-z0-9-]*$/.test(v)) throw new Error(`"${v}" is not a mode`)
          v == null || v === '' ? link.delete(k) : link.set(k, v)
        }
        n.link = [...link].sort(([a], [b]) => (a < b ? -1 : 1))
        result.changed.push(id)
      }
      break
    }
    case 'replace_html': {
      // The preview replaces a vector's markup in place (edited anchors, fill, stroke; D-161).
      const n = need(op.id)
      if (n.kind === 'svg' && /^<svg[\s>]/i.test(op.html.trim())) {
        n.svg = op.html.trim()
        result.changed.push(op.id)
      }
      break
    }
    case 'set_material': {
      const KNOWN =
        /^(kind|preset|blur|saturate|tint|tint-amount|thickness|bezel|refraction|rim|rim-angle|dispersion|glow|shadow|grain|contrast|shader|glsl|colors|speed)$/
      for (const id of op.ids) {
        const n = need(id)
        const mat = new Map(n.mat ?? [])
        for (const [k, v] of Object.entries(op.material)) {
          if (!KNOWN.test(k)) throw new Error(`"${k}" is not a material setting`)
          v == null || v === '' ? mat.delete(k) : mat.set(k, String(v).trim())
        }
        n.mat = [...mat].sort((a, b) => (a[0] < b[0] ? -1 : 1))
        result.changed.push(id)
      }
      break
    }
  }
}

/** Every page's node maps, for the preview's drafts (D-247). */
export const draftPages = {
  nodes: (id: string) => page(id).nodes,
  add(of: string, nodes: Map<string, NodeData>): string {
    const from = pages.get(of)
    if (!from) throw new Error(`no page ${of}`)
    const id = `page${++seq}`
    pages.set(id, {
      project: from.project,
      name: `${from.name} draft`,
      order: `W${pages.size}`,
      state: { nodes, undo: [], redo: [] },
    })
    return id
  },
  replace(id: string, next: Map<string, NodeData>) {
    change(id, (nodes) => {
      for (const k of [...nodes.keys()]) if (!next.has(k)) nodes.delete(k)
      for (const [k, v] of next) nodes.set(k, v)
    })
  },
  remove: (id: string) => void pages.delete(id),
  /** A frame drawn as an SVG picture: the browser has no render window. */
  picture(id: string, frame: string): string | null {
    const n = page(id).nodes.get(frame)
    if (!n?.frame) return null
    const { w, h } = n.frame
    const el = new DOMParser().parseFromString(toHtml(page(id), frame, false), 'text/html').body.firstElementChild
    const body = el ? new XMLSerializer().serializeToString(el) : ''
    return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><foreignObject width="100%" height="100%">${body}</foreignObject></svg>`)}`
  },
}

/** A token renamed wherever it is used: other tokens, and every page's layers (D-246). */
export function renameVar<T extends { light: string; dark?: string | null }>(
  tokens: T[],
  old: string,
  to: string,
): T[] {
  const re = new RegExp(`(--)${old}(?=(-tracking)?(?![a-z0-9-]))`, 'g')
  const swap = <V>(v: V): V => JSON.parse(JSON.stringify(v).replace(re, `$1${to}`)) as V
  for (const id of pages.keys())
    change(id, (nodes) => {
      for (const k of [...nodes.keys()]) {
        const n = Map.prototype.get.call(nodes, k) as NodeData
        if (JSON.stringify(n.style).match(re)) nodes.set(k, { ...n, style: swap(n.style) })
      }
    })
  return swap(tokens)
}

export const previewBackend: DocBackend = {
  async reset() {
    ensureFirstPage()
  },
  async recent() {
    return [...projects.values()]
      .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.openedAt - a.openedAt)
      .map((p) => ({
        path: p.path,
        name: p.name,
        openedAt: p.openedAt,
        pinned: p.pinned,
        exists: true,
        thumb: null,
        editedAt: p.openedAt,
        folder: p.folder ?? null,
        archived: p.archived ?? false,
      }))
  },
  async openProject(path) {
    const p = [...projects.values()].find((x) => x.path === path)
    if (!p) throw new Error(`${path} is not a Beryl project`)
    p.openedAt = Date.now()
    ensureFirstPage()
    return info(p)
  },
  async createProject(name) {
    let n = name.trim() || 'Untitled project'
    const taken = new Set([...projects.values()].map((p) => p.name))
    for (let i = 2; taken.has(n); i++) n = `${name.trim()} ${i}`
    const p: PreviewProject = {
      id: `proj${++seq}`,
      name: n,
      path: `preview://${n}`,
      pinned: false,
      openedAt: Date.now(),
    }
    projects.set(p.id, p)
    pages.set(`page${++seq}`, {
      project: p.id,
      name: 'Page 1',
      order: 'V',
      state: { nodes: new Map(), undo: [], redo: [] },
    })
    return info(p)
  },
  async closeProject() {},
  async pinProject(path, pinned) {
    for (const p of projects.values()) if (p.path === path) p.pinned = pinned
  },
  async archiveProject(path, archived) {
    for (const p of projects.values())
      if (p.path === path) {
        p.archived = archived
        if (archived) p.pinned = false
      }
  },
  async forgetProject(path) {
    for (const [id, p] of projects) if (p.path === path && id !== 'preview') projects.delete(id)
  },
  async folders() {
    return folders.map((f) => ({ ...f }))
  },
  async deleteProject(path) {
    const p = [...projects.values()].find((x) => x.path === path)
    if (!p) throw new Error('No such project')
    projects.delete(p.id)
    return p.name
  },
  async backups() {
    const live = new Set([...projects.values()].map((p) => p.path))
    return backups.map((b) => ({ ...b.item, originalExists: live.has(b.item.path) }))
  },
  async backupNow(path) {
    const p = [...projects.values()].find((x) => x.path === path)
    if (!p) throw new Error('No such project')
    const item = backupOf(p, 'manual')
    backups.unshift({ item, project: { ...p } })
    return item
  },
  async restoreBackup(file) {
    const i = backups.findIndex((b) => b.item.file === file)
    const b = backups[i]
    if (!b) throw new Error(`${file} is not a Beryl backup`)
    const live = [...projects.values()].some((p) => p.path === b.project.path)
    if (!live) {
      projects.set(b.project.id, { ...b.project, openedAt: Date.now() })
      if (b.item.kind === 'deleted') backups.splice(i, 1)
      return info(b.project)
    }
    // The original is still there: a copy beside it with its own id and pages.
    const taken = new Set([...projects.values()].map((p) => p.name))
    let name = `${b.project.name} (restored)`
    for (let n = 2; taken.has(name); n++) name = `${b.project.name} (restored) ${n}`
    const copy: PreviewProject = {
      id: `proj${++seq}`,
      name,
      path: `preview://${name}`,
      pinned: false,
      openedAt: Date.now(),
    }
    projects.set(copy.id, copy)
    for (const [, pg] of [...pages]) {
      if (pg.project !== b.project.id) continue
      pages.set(`page${++seq}`, {
        ...pg,
        project: copy.id,
        state: { ...pg.state, nodes: new Map(pg.state.nodes), undo: [], redo: [] },
      })
    }
    return info(copy)
  },
  async removeBackup(file) {
    const i = backups.findIndex((b) => b.item.file === file)
    if (i >= 0) backups.splice(i, 1)
  },
  async revealBackups() {},
  async pickBackupFile() {
    return null
  },
  async createFolder(name) {
    const n = name.trim()
    if (!n) throw new Error('a folder needs a name')
    const f = { id: `fold${++seq}`, name: n }
    folders.push(f)
    return { ...f }
  },
  async renameFolder(id, name) {
    const f = folders.find((x) => x.id === id)
    if (!f) throw new Error('No such folder')
    if (!name.trim()) throw new Error('a folder needs a name')
    f.name = name.trim()
  },
  async deleteFolder(id) {
    const i = folders.findIndex((x) => x.id === id)
    if (i >= 0) folders.splice(i, 1)
    for (const p of projects.values()) if (p.folder === id) p.folder = null
  },
  async setProjectFolder(path, folder) {
    if (folder && !folders.some((f) => f.id === folder)) throw new Error('No such folder')
    for (const p of projects.values()) if (p.path === path) p.folder = folder
  },
  async setThumbnail() {},
  async pickFolder() {
    return null
  },
  async versions(_project, pageId) {
    return [...versions.values()]
      .filter((v) => v.page === pageId)
      .sort((a, b) => b.ts - a.ts)
      .map(({ id, kind, ts, label }) => ({ id, kind, ts, label }))
  },
  async saveVersion(_project, pageId, label, auto) {
    const v = {
      id: `v${++seq}`,
      kind: auto ? 'auto' : 'manual',
      ts: Date.now() + seq / 1000,
      label,
      page: pageId,
      nodes: page(pageId).nodes,
    }
    versions.set(v.id, v)
    return { id: v.id, kind: v.kind, ts: v.ts, label }
  },
  async restoreVersion(_project, id) {
    const v = versions.get(id)
    if (!v) throw new Error('That version no longer exists')
    change(v.page, (nodes) => {
      for (const k of [...nodes.keys()]) if (!v.nodes.has(k)) nodes.delete(k)
      for (const [k, n] of v.nodes) nodes.set(k, structuredClone(n))
    })
  },
  async pages(project) {
    ensureFirstPage()
    return [...pages].filter(([, p]) => p.project === project).map(([id, p]) => ({ id, name: p.name, order: p.order }))
  },
  async createPage(project, name) {
    const id = `page${++seq}`
    const order = `W${pages.size}`
    pages.set(id, { project, name, order, state: { nodes: new Map(), undo: [], redo: [] } })
    return { id, name, order }
  },
  async renamePage(_project, id, name) {
    const p = pages.get(id)
    if (p) p.name = name
  },
  async deletePage(project, id) {
    if ([...pages.values()].filter((p) => p.project === project).length > 1) pages.delete(id)
  },
  async subscribe(_project, pageId, onPatch) {
    ensureFirstPage()
    const id = ++seq
    listeners.set(id, { page: pageId, fn: onPatch })
    return { id, nodes: [...page(pageId).nodes.values()].map((n) => structuredClone(n)) }
  },
  async unsubscribe(_project, id) {
    listeners.delete(id)
  },
  async applyOps(_project, pageId, frame, ops) {
    const result: OpsResult = {
      applied: true,
      rev: null,
      changed: [],
      created: [],
      deleted: [],
      idMap: [],
      dropped: [],
      warnings: [],
      conflicts: [],
      fresh: [],
      replayed: false,
    }
    change(pageId, (nodes) => {
      const marks = opsHook?.before(nodes, ops) ?? null
      ops.forEach((op, i) => {
        try {
          applyOp(nodes, op, frame, result)
        } catch (e) {
          throw new Error(`ops[${i}]: ${(e as Error).message}`)
        }
      })
      opsHook?.after(nodes, ops, result, marks)
    })
    opsHook?.settled(pageId)
    return result
  },
  async createFrame(_project, pageId, name, box) {
    return change(pageId, (nodes) => {
      const id = newId()
      const top = [...nodes.values()].filter((n) => n.parent == null).length
      nodes.set(id, {
        id,
        kind: 'frame',
        tag: 'div',
        parent: null,
        root: id,
        order: orderKey(top + 1),
        name,
        role: null,
        attrs: [],
        style: [['background', '#ffffff']],
        text: [],
        svg: null,
        hidden: false,
        locked: false,
        frame: box,
        mat: [],
        link: [],
      })
      return id
    })
  },
  async updateFrame(_project, pageId, id, box, name) {
    change(pageId, (nodes) => {
      const n = nodes.get(id)
      if (!n) return
      n.frame = box
      if (name !== undefined && name !== null) n.name = name
    })
  },
  async deleteFrames(_project, pageId, ids) {
    change(pageId, (nodes) => {
      const s: PageState = { nodes, undo: [], redo: [] }
      for (const id of ids) for (const d of subtree(s, id)) nodes.delete(d)
    })
  },
  async moveFrames(_project, pageId, to, ids) {
    const s = page(pageId)
    const moved = ids.flatMap((id) => subtree(s, id)).flatMap((id) => s.nodes.get(id) ?? [])
    change(to, (nodes) => {
      for (const n of moved) nodes.set(n.id, n)
    })
    change(pageId, (nodes) => {
      for (const n of moved) nodes.delete(n.id)
    })
    return { links: 0 }
  },
  async html(_project, pageId, id, meta) {
    return toHtml(page(pageId), id, meta)
  },
  async undo(_project, pageId) {
    return step(pageId, 'undo')
  },
  async redo(_project, pageId) {
    return step(pageId, 'redo')
  },
  async library() {
    return [...previewLibrary()]
  },
  async designSkills() {
    const bundled: [string, string][] = [
      ['impeccable', 'Impeccable'],
      ['taste', 'Taste'],
      ['ui-ux-pro-max', 'UI UX Pro Max'],
      ['frontend-design', 'Frontend design'],
      ['website', 'Website'],
    ]
    return [
      ...bundled.map(([topic, name]) => ({ topic, name, library: false })),
      ...previewLibrary()
        .filter((i) => i.kind === 'skill')
        .map((i) => ({ topic: `lib/${i.name}`, name: i.name, library: true })),
    ]
  },
  async removeLibraryItem(id) {
    const list = previewLibrary()
    const i = list.findIndex((x) => x.id === id)
    if (i >= 0) list.splice(i, 1)
  },
  async updateLibraryItem() {
    throw new Error('Updating fetches the source again: run Beryl as the desktop app')
  },
}

/** The browser preview's library: empty, or what a test put in `window.__berylLibrary`. */
function previewLibrary(): LibraryItem_Serialize[] {
  const w = window as unknown as { __berylLibrary?: LibraryItem_Serialize[] }
  w.__berylLibrary ??= []
  return w.__berylLibrary
}

/** The component engine's view of the preview's pages (D-158; registered by design/components). */
export interface OpsHook {
  before: (nodes: Map<string, NodeData>, ops: Op[]) => unknown
  after: (nodes: Map<string, NodeData>, ops: Op[], result: OpsResult, marks: unknown) => void
  /** After a change on a page settles (ops, undo, redo): mains that changed re-sync instances. */
  settled: (pageId: string) => void
}
let opsHook: OpsHook | null = null
export const previewPages = {
  setHook(h: OpsHook) {
    opsHook = h
  },
  ids: () => [...pages.keys()],
  nodes: (pageId: string) => page(pageId).nodes,
  change,
  newId,
  subtree: (pageId: string, id: string) => subtree(page(pageId), id),
  kids: (pageId: string, id: string) => kids(page(pageId), id),
}

function step(pageId: string, dir: 'undo' | 'redo'): boolean {
  const s = page(pageId)
  const from = dir === 'undo' ? s.undo : s.redo
  const to = dir === 'undo' ? s.redo : s.undo
  const snap = from.pop()
  if (!snap) return false
  to.push(s.nodes)
  const before = s.nodes
  s.nodes = snap
  emit(pageId, diff(pageId, before, s.nodes))
  opsHook?.settled(pageId)
  return true
}

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
const escAttr = (s: string) => esc(s).replace(/"/g, '&quot;')
const MARK_ORDER = ['a', 'strong', 'b', 'em', 'i', 'u', 's', 'mark', 'small', 'sub', 'sup', 'code', 'span']

function toHtml(s: PageState, id: string, meta: boolean): string {
  const n = s.nodes.get(id)
  if (!n) return ''
  if (n.kind === 'svg') return n.svg ?? ''
  const runs = n.text
    .map((r) => {
      if (r.br) return '<br>'
      let t = esc(r.text)
      for (const m of [...MARK_ORDER].reverse()) {
        const v = r.marks?.[m]
        if (v === undefined) continue
        const attr = m === 'a' && v ? ` href="${escAttr(v)}"` : m === 'span' && v ? ` style="${escAttr(v)}"` : ''
        t = `<${m}${attr}>${t}</${m}>`
      }
      return t
    })
    .join('')
  if (n.tag === '#text') return runs
  const attrs = [
    ...(meta ? [['data-b-id', n.id] as [string, string]] : []),
    ...(meta && n.name ? [['data-b-name', n.name] as [string, string]] : []),
    // Links agents and the player read (as the Rust serializer writes them).
    ...(meta
      ? (n.link ?? [])
          .filter(([k]) =>
            /^(screen|taste|component|slot|go|go-anim|go-ms|approval|mirrors|device|screen-state|bp-\d+)$/.test(k),
          )
          .map(([k, v]) => [`data-b-${k}`, v] as [string, string])
      : []),
    ...n.attrs,
    ...(n.style.length ? [['style', n.style.map(([k, v]) => `${k}: ${v}`).join('; ')] as [string, string]] : []),
  ]
    .map(([k, v]) => ` ${k}="${escAttr(v)}"`)
    .join('')
  const tag = n.kind === 'frame' ? 'div' : n.tag
  if (['img', 'br', 'hr', 'input'].includes(tag)) return `<${tag}${attrs}>`
  const inner =
    n.kind === 'text'
      ? runs
      : kids(s, n.id)
          .map((c) => toHtml(s, c.id, meta))
          .join('')
  return `<${tag}${attrs}>${inner}</${tag}>`
}
