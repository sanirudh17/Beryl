// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Which frames lie behind which solid ones (D-284). A frame whose visible part is behind a solid
 * frame cannot be seen, so it need not spend the graphics memory the panels share (budget.ts).
 */

import { create } from 'zustand'
import { useDoc } from '../doc/store'
import { type Box, toBox } from '../doc/types'
import { deviceId } from './devices'
import { intersects } from './geometry'
import { useLive } from './live'

/** For each frame, the boxes of the solid frames above it that touch it. Most frames have none. */
export const useCover = create<{ over: Map<string, Box[]> }>(() => ({ over: new Map() }))

/** Frames that reported painting an opaque box, corner to corner. */
const solid = new Set<string>()

const same = (a: Box[] | undefined, b: Box[]) =>
  a?.length === b.length &&
  a.every((r, i) => {
    const o = b[i]
    return o && r.x === o.x && r.y === o.y && r.w === o.w && r.h === o.h
  })

function recompute() {
  const { nodes, children } = useDoc.getState()
  const live = useLive.getState().boxes
  const before = useCover.getState().over
  const over = new Map<string, Box[]>()
  /** Solid frames above the one being looked at: the walk goes from the top down. */
  const above: Box[] = []
  let changed = false
  for (const id of [...(children.get('') ?? [])].reverse()) {
    const n = nodes.get(id)
    if (!n?.frame) continue
    const box = live.get(id) ?? toBox(n.frame)
    const hits = above.filter((b) => intersects(b, box))
    if (hits.length) {
      const was = before.get(id)
      if (was && same(was, hits)) over.set(id, was)
      else {
        over.set(id, hits)
        changed = true
      }
    }
    // A device rounds its screen's corners, so what is behind shows there.
    if (solid.has(id) && !n.hidden && !deviceId(n)) above.push(box)
  }
  if (changed || over.size !== before.size) useCover.setState({ over })
}

/** A frame says whether it is solid; one that has gone is not. */
export function setSolid(id: string, on: boolean) {
  if (solid.has(id) === on) return
  if (on) solid.add(id)
  else solid.delete(id)
  recompute()
}

useDoc.subscribe((s, p) => {
  if (s.nodes === p.nodes && s.children === p.children) return
  const now = s.children.get('') ?? []
  // Work inside a frame does not move frames.
  if (now === p.children.get('') && now.every((id) => s.nodes.get(id) === p.nodes.get(id))) return
  recompute()
})
useLive.subscribe((s, p) => {
  if (s.boxes !== p.boxes) recompute()
})
