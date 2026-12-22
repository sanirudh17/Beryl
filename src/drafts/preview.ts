// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Drafts in the browser preview (D-247): enough of the engine's rules to see and test the UI. The
 * app compares and merges in Rust (`beryl-core/src/drafts.rs`).
 */

import type { Applied, Comparison, Draft, DraftChange, DraftConflict, DraftFrame } from '../bindings'
import { draftPages } from '../doc/preview'
import type { NodeData } from '../doc/types'

type Nodes = Map<string, NodeData>
const drafts = new Map<string, Draft & { was: Nodes }>()
let seq = 0

const FIELDS = ['parent', 'order', 'name', 'tag', 'attrs', 'style', 'text', 'svg', 'hidden', 'frame', 'mat', 'link']
const at = (n: NodeData, f: string) => JSON.stringify((n as unknown as Record<string, unknown>)[f] ?? null)
const fieldsOf = (a: NodeData, b: NodeData) => FIELDS.filter((f) => at(a, f) !== at(b, f))
const nameOf = (n: NodeData | undefined) =>
  n?.name ??
  ((n?.text ?? [])
    .map((r) => r.text)
    .join('')
    .slice(0, 90) ||
    `<${n?.tag ?? 'layer'}>`)
const copy = (m: Nodes): Nodes => new Map([...m].map(([k, v]) => [k, structuredClone(v)]))

function need(id: string) {
  const d = drafts.get(id) ?? [...drafts.values()].find((x) => x.page === id)
  if (!d) throw new Error(`no draft ${id}`)
  return d
}

export const previewDrafts = {
  list: (): Draft[] => [...drafts.values()].map(({ was: _, ...d }) => d),
  start(of: string, by: string, note: string | null = null): Draft {
    const id = `d${++seq}`
    const was = copy(draftPages.nodes(of))
    const page = draftPages.add(of, copy(was))
    const d = { id, page, of, by, base: '', note, created: Date.now(), was }
    drafts.set(id, d)
    const { was: _, ...out } = d
    return out
  },
  compare(id: string): Comparison {
    const { was, ...draft } = need(id)
    const mine = draftPages.nodes(draft.page)
    const page = draftPages.nodes(draft.of)
    const changes: DraftChange[] = []
    const conflicts: DraftConflict[] = []
    for (const key of new Set([...was.keys(), ...mine.keys()])) {
      const [b, d, p] = [was.get(key), mine.get(key), page.get(key)]
      const fields = b && d ? fieldsOf(b, d) : []
      if (b && d && !fields.length) continue
      const n = d ?? b
      const frame = n?.frame ? key : (n?.root ?? null)
      const group = !b
        ? 'added'
        : !d
          ? 'removed'
          : fields.includes('text')
            ? 'text'
            : fields.includes('style')
              ? 'colour'
              : 'layout'
      changes.push({ id: key, name: nameOf(n), frame, group, fields } as DraftChange)
      const both = b && d && p ? fields.filter((f) => at(b, f) !== at(p, f) && at(d, f) !== at(p, f)) : []
      if (both.length) conflicts.push({ id: key, name: nameOf(n), frame, fields: both, deletedIn: null })
      else if (b && d && !p) conflicts.push({ id: key, name: nameOf(n), frame, fields: [], deletedIn: 'page' })
    }
    const frames: DraftFrame[] = []
    for (const c of changes) {
      const f = frames.find((x) => x.id === c.frame)
      if (f) f.changes += 1
      else if (c.frame)
        frames.push({
          id: c.frame,
          name: nameOf(mine.get(c.frame) ?? was.get(c.frame)),
          page: page.get(c.frame)?.frame ?? null,
          draft: mine.get(c.frame)?.frame ?? null,
          changes: 1,
        })
    }
    return { draft, changes, frames, conflicts }
  },
  apply(id: string, take: string[], keep: string[]): Applied {
    const d = need(id)
    const { changes, conflicts } = previewDrafts.compare(id)
    if (conflicts.some((c) => !take.includes(c.id) && !keep.includes(c.id))) throw new Error('choose for each conflict')
    const mine = draftPages.nodes(d.page)
    const next = copy(draftPages.nodes(d.of))
    for (const c of changes) {
      if (keep.includes(c.id)) continue
      const n = mine.get(c.id)
      if (n) next.set(c.id, structuredClone(n))
      else next.delete(c.id)
    }
    draftPages.replace(d.of, next)
    draftPages.remove(d.page)
    drafts.delete(d.id)
    return { page: d.of, before: '', after: '', changed: changes.length }
  },
  discard(id: string) {
    const d = need(id)
    draftPages.remove(d.page)
    drafts.delete(d.id)
  },
}
