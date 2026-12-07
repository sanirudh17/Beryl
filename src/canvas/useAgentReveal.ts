// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Smoothly reveals a frame an agent starts writing to when it is mostly out of view (< 25% of its
 * area visible inside the free canvas area), keeping currently visible frames as context unless
 * that would zoom out below half the current zoom. Never interrupts while the user is panning,
 * editing text, typing in a field, or interacted within the last 1.5 s, and triggers at most once
 * per (agent client, frame).
 *
 * Adapted from Synara Design's `useCanvasAgentReveal.ts` (MIT, Copyright (c) 2026 T3 Tools Inc.,
 * Copyright (c) 2026 Emanuele Di Pietro; see NOTICE).
 */

import { type RefObject, useEffect, useRef } from 'react'
import { usePresence } from '../agents/presence'
import { frameBox, useDoc } from '../doc/store'
import { useUi } from '../state/ui'
import { viewport, zoomToRect } from './commands'
import { type Rect, union } from './geometry'
import { useLive } from './live'
import { rootOf, useSel } from './selection'

export const AGENT_REVEAL_IDLE_MS = 1500
export const AGENT_REVEAL_MIN_VISIBLE_SHARE = 0.25
const MIN_CONTEXT_ZOOM_SHARE = 0.5

/** Share of `r` (world coords) currently inside the unobstructed canvas viewport. */
export function visibleShare(
  r: Rect,
  view: { zoom: number; panX: number; panY: number },
  bounds: { left: number; right: number; top: number; bottom: number; width: number; height: number },
): number {
  const sx = view.panX + r.x * view.zoom
  const sy = view.panY + r.y * view.zoom
  const sr = sx + r.w * view.zoom
  const sb = sy + r.h * view.zoom
  const area = (sr - sx) * (sb - sy)
  if (area <= 0) return 0
  const vl = bounds.left
  const vt = bounds.top
  const vr = bounds.width - bounds.right
  const vb = bounds.height - bounds.bottom
  if (vr <= vl || vb <= vt) return 1
  const sw = Math.max(0, Math.min(sr, vr) - Math.max(sx, vl))
  const sh = Math.max(0, Math.min(sb, vb) - Math.max(sy, vt))
  return (sw * sh) / area
}

function isEditingAField(): boolean {
  const active = document.activeElement
  if (!(active instanceof HTMLElement)) return false
  return active.isContentEditable || active.matches('input, textarea, select')
}

export function useAgentReveal(root: RefObject<HTMLDivElement | null>) {
  const handled = useRef(new Set<string>())
  const lastInput = useRef(0)

  useEffect(() => {
    const el = root.current
    if (!el) return
    const note = () => {
      lastInput.current = performance.now()
    }
    for (const type of ['pointerdown', 'keydown', 'wheel'] as const) {
      el.addEventListener(type, note, { capture: true, passive: true })
    }
    return () => {
      for (const type of ['pointerdown', 'keydown', 'wheel'] as const) {
        el.removeEventListener(type, note, { capture: true })
      }
    }
  }, [root])

  useEffect(() => {
    const check = () => {
      const { project, pageId, nodes, children } = useDoc.getState()
      if (!project || !pageId || viewport.width < 40 || viewport.height < 40) return
      const agents = usePresence.getState().agents
      const liveClients = new Set(Object.keys(agents))
      for (const pair of handled.current) {
        const sep = pair.indexOf('\n')
        if (!liveClients.has(pair.slice(0, sep))) handled.current.delete(pair)
      }
      const frameIds = children.get('') ?? []
      const frameRects = new Map<string, Rect>()
      for (const id of frameIds) frameRects.set(id, frameBox(nodes.get(id)))

      for (const agent of Object.values(agents)) {
        if (agent.project !== project.id || agent.page !== pageId || agent.focus.length === 0) continue
        const targetId = agent.focus[0]
        const fid = targetId ? (frameRects.has(targetId) ? targetId : rootOf(nodes, targetId)) : null
        if (!fid) continue
        const rect = frameRects.get(fid)
        if (!rect) continue
        const pair = `${agent.client}\n${fid}`
        if (handled.current.has(pair)) continue
        handled.current.add(pair)

        const ui = useUi.getState()
        const view = { zoom: ui.zoom, panX: ui.panX, panY: ui.panY }
        if (visibleShare(rect, view, viewport) >= AGENT_REVEAL_MIN_VISIBLE_SHARE) continue

        const live = useLive.getState()
        const busy = !!useSel.getState().editing || !!live.marquee || !!live.draft || live.boxes.size > 0
        if (busy || isEditingAField() || performance.now() - lastInput.current < AGENT_REVEAL_IDLE_MS) continue

        const context: Rect[] = []
        for (const [id, r] of frameRects) {
          if (id !== fid && visibleShare(r, view, viewport) > 0) context.push(r)
        }
        const withContext = union([...context, rect])
        const freeW = Math.max(1, viewport.width - viewport.left - viewport.right - 64)
        const freeH = Math.max(1, viewport.height - viewport.top - viewport.bottom - 64)
        const zoomWithContext = withContext ? Math.min(ui.zoom, freeW / withContext.w, freeH / withContext.h) : 0
        zoomToRect(zoomWithContext >= ui.zoom * MIN_CONTEXT_ZOOM_SHARE ? withContext : rect, ui.zoom)
      }
    }

    const u1 = usePresence.subscribe(check)
    const u2 = useDoc.subscribe((s, p) => {
      if (s.pageId !== p.pageId) handled.current.clear()
      if (s.children !== p.children) check()
    })
    return () => {
      u1()
      u2()
    }
  }, [])
}
