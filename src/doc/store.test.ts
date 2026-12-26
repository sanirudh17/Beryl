// SPDX-License-Identifier: AGPL-3.0-only
import { afterEach, describe, expect, it } from 'vitest'
import { useDoc } from './store'
import type { NodeData } from './types'

const node = (id: string, parent: string | null, order: string, kind: NodeData['kind'] = 'el'): NodeData => ({
  id,
  kind,
  tag: kind === 'frame' ? 'frame' : 'div',
  parent,
  root: parent ?? id,
  order,
  name: null,
  role: null,
  attrs: [],
  style: [],
  text: [],
  svg: null,
  hidden: false,
  locked: false,
  frame: kind === 'frame' ? { x: 0, y: 0, w: 400, h: 300 } : null,
  mat: [],
  link: [],
})

function fullIndex(nodes: Map<string, NodeData>): Map<string, string[]> {
  const byParent = new Map<string, NodeData[]>()
  for (const n of nodes.values()) {
    const k = n.parent ?? ''
    const list = byParent.get(k) ?? []
    list.push(n)
    byParent.set(k, list)
  }
  const out = new Map<string, string[]>()
  for (const [k, list] of byParent) {
    list.sort((a, b) => (a.order < b.order ? -1 : a.order > b.order ? 1 : a.id < b.id ? -1 : 1))
    out.set(
      k,
      list.map((n) => n.id),
    )
  }
  return out
}

describe('useDoc.applyPatch incremental index', () => {
  afterEach(() => {
    useDoc.setState({ nodes: new Map(), children: new Map(), revs: new Map(), version: 0 })
  })

  it('matches a full re-index across inserts, reorders, reparents, style edits and deletes', () => {
    const initial = [
      node('f1', null, 'a', 'frame'),
      node('f2', null, 'b', 'frame'),
      node('c1', 'f1', 'a'),
      node('c2', 'f1', 'c'),
      node('c3', 'f1', 'b'),
      node('g1', 'c1', 'a'),
    ]
    const map = new Map(initial.map((n) => [n.id, n]))
    useDoc.setState({ nodes: map, children: fullIndex(map), revs: new Map(), version: 1 })

    const check = () => {
      const s = useDoc.getState()
      expect(s.children).toEqual(fullIndex(s.nodes))
    }

    // Insert + reorder under f1, style-only edit on g1
    useDoc.getState().applyPatch({
      page: 'p1',
      frames: [{ frame: 'f1', rev: 2 }],
      put: [node('c4', 'f1', 'ab'), node('c2', 'f1', 'aa'), { ...node('g1', 'c1', 'a'), style: [['color', 'red']] }],
      del: [],
    })
    check()
    expect(useDoc.getState().children.get('f1')).toEqual(['c1', 'c2', 'c4', 'c3'])

    // Reparent c3 from f1 to f2 and delete c4
    useDoc.getState().applyPatch({
      page: 'p1',
      frames: [{ frame: 'f1', rev: 3 }],
      put: [node('c3', 'f2', 'a')],
      del: ['c4'],
    })
    check()
    expect(useDoc.getState().children.get('f1')).toEqual(['c1', 'c2'])
    expect(useDoc.getState().children.get('f2')).toEqual(['c3'])

    // Delete container c1 and its child g1
    useDoc.getState().applyPatch({
      page: 'p1',
      frames: [{ frame: 'f1', rev: 4 }],
      put: [],
      del: ['c1', 'g1'],
    })
    check()
    expect(useDoc.getState().children.has('c1')).toBe(false)

    // Style-only edit leaves children reference unchanged (zero index work)
    const prevChildren = useDoc.getState().children
    useDoc.getState().applyPatch({
      page: 'p1',
      frames: [{ frame: 'f1', rev: 5 }],
      put: [{ ...node('c2', 'f1', 'aa'), style: [['opacity', '0.5']] }],
      del: [],
    })
    expect(useDoc.getState().children).toBe(prevChildren)
  })
})

describe('switching pages quickly', () => {
  it('going back while the next page loads stays on the first', async () => {
    const { backend } = await import('./backend')
    const project = await backend.createProject('Quick')
    const d = useDoc.getState()
    await d.show(project, null)
    const home = useDoc.getState().pageId as string
    const other = await backend.createPage(project.id, 'Other')
    const away = d.switchPage(other.id)
    const back = d.switchPage(home)
    await Promise.all([away, back])
    expect(useDoc.getState().pageId).toBe(home)
    expect(useDoc.getState().sub).not.toBeNull()
  })
})
