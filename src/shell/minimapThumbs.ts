// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Small pictures of the page's frames for the minimap (D-207, after OpenPencil's minimap
 * thumbnails). Each frame is drawn off screen at a power-of-two size, so panning and zooming,
 * which only widen the map, reuse what was drawn; a frame is drawn again only when its revision
 * changes, a moment after edits settle, one frame at a time, and never while the canvas moves.
 * Drawn pictures are kept by what they show, so coming back to a page draws nothing again (D-258).
 * Desktop only: in a browser the map keeps its plain boxes.
 */

import { useEffect, useMemo, useReducer, useRef } from 'react'
import { commands } from '../bindings'
import { inTauri } from '../state/settings'
import { readPersistedThumb, writePersistedThumb } from './thumbStore'

export interface ThumbRequest {
  id: string
  rev: number
  size: number
  w: number
  h: number
}

interface Thumb {
  key: string
  bitmap: ImageBitmap
}

/** Wait past initial frame mounting and fonts so thumbnail work never contends with page open. */
const SETTLE_MS = 1800
/** Beyond this many frames the map keeps boxes; drawing more would cost more than it shows. */
const MAX_FRAMES = 40

/** Pictures by the document they were drawn from; the oldest go first. Each is at most a few dozen KB. */
const drawn = new Map<string, ImageBitmap>()
const MAX_DRAWN = 240

async function fingerprint(text: string): Promise<string> {
  const hash = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))
  return [...new Uint8Array(hash)].map((b) => b.toString(16).padStart(2, '0')).join('')
}

/** Waits until the canvas is still and Beryl is on screen, so drawing never competes with a pan. */
async function quiet(cancelled: () => boolean) {
  while (!cancelled() && (document.hidden || 'canvasMoving' in document.documentElement.dataset))
    await new Promise((r) => setTimeout(r, document.hidden ? 1000 : 200))
}

const keyOf = (r: ThumbRequest) => `${r.rev}:${r.size}`

export function useMinimapThumbs(requests: ThumbRequest[]): Map<string, ImageBitmap> {
  const store = useRef(new Map<string, Thumb>())
  const [made, bump] = useReducer((n: number) => n + 1, 0)
  const signature = requests.map((r) => `${r.id}@${keyOf(r)}`).join('|')
  const latest = useRef(requests)
  latest.current = requests

  // biome-ignore lint/correctness/useExhaustiveDependencies: the signature stands for the requests
  useEffect(() => {
    if (!inTauri) return
    let cancelled = false
    const timer = setTimeout(async () => {
      const wanted = latest.current.slice(0, MAX_FRAMES)
      const keep = new Set(wanted.map((r) => r.id))
      for (const id of store.current.keys()) {
        if (!keep.has(id)) {
          store.current.delete(id)
        }
      }
      const { frameDocument } = await import('../canvas/render')
      for (const r of wanted) {
        await quiet(() => cancelled)
        if (cancelled) return
        if (store.current.get(r.id)?.key === keyOf(r)) continue
        try {
          const doc = await frameDocument(r.id, { still: true })
          const scale = r.size / Math.max(r.w, r.h, 1)
          const print = `${doc.w}x${doc.h}@${scale} ${await fingerprint(doc.html)}`
          let bitmap = drawn.get(print)
          drawn.delete(print)
          if (!bitmap) {
            const saved = await readPersistedThumb(print)
            if (saved) {
              bitmap = await createImageBitmap(saved).catch(() => undefined)
            }
          }
          if (!bitmap) {
            await quiet(() => cancelled)
            if (cancelled) return
            const png = await commands.renderHtml(doc.html, doc.w, doc.h, scale)
            const blob = new Blob([new Uint8Array(png)], { type: 'image/png' })
            void writePersistedThumb(print, blob)
            bitmap = await createImageBitmap(blob)
          }
          drawn.set(print, bitmap)
          // Not closed: a map may still be showing it. The browser frees it when nothing does.
          for (const old of drawn.keys()) {
            if (drawn.size <= MAX_DRAWN) break
            drawn.delete(old)
          }
          if (cancelled) return
          store.current.set(r.id, { key: keyOf(r), bitmap })
          bump()
        } catch {
          // A picture is a nicety: the frame keeps its box.
        }
      }
    }, SETTLE_MS)
    return () => {
      cancelled = true
      clearTimeout(timer)
    }
  }, [signature])

  useEffect(
    () => () => {
      store.current.clear()
    },
    [],
  )

  // The same map until a picture lands, so the canvas knows when it has something new to draw.
  // biome-ignore lint/correctness/useExhaustiveDependencies: these say when the pictures changed
  return useMemo(() => new Map([...store.current].map(([id, t]) => [id, t.bitmap])), [made, signature])
}
