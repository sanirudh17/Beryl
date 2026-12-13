// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Small pictures of the page's frames for the minimap (D-207, after OpenPencil's minimap
 * thumbnails). Each frame is drawn off screen at a power-of-two size, so panning and zooming,
 * which only widen the map, reuse what was drawn; a frame is drawn again only when its revision
 * changes, a moment after edits settle, one frame at a time. Desktop only: in a browser the map
 * keeps its plain boxes.
 */

import { useEffect, useReducer, useRef } from 'react'
import { commands } from '../bindings'
import { inTauri } from '../state/settings'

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

const SETTLE_MS = 600
/** Beyond this many frames the map keeps boxes; drawing more would cost more than it shows. */
const MAX_FRAMES = 40

const keyOf = (r: ThumbRequest) => `${r.rev}:${r.size}`

export function useMinimapThumbs(requests: ThumbRequest[]): Map<string, ImageBitmap> {
  const store = useRef(new Map<string, Thumb>())
  const [, bump] = useReducer((n: number) => n + 1, 0)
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
      for (const [id, t] of store.current) {
        if (!keep.has(id)) {
          t.bitmap.close()
          store.current.delete(id)
        }
      }
      const { frameDocument } = await import('../canvas/render')
      for (const r of wanted) {
        if (cancelled) return
        if (store.current.get(r.id)?.key === keyOf(r)) continue
        try {
          const doc = await frameDocument(r.id, { still: true })
          const scale = r.size / Math.max(r.w, r.h, 1)
          const png = await commands.renderHtml(doc.html, doc.w, doc.h, scale)
          const bitmap = await createImageBitmap(new Blob([new Uint8Array(png)], { type: 'image/png' }))
          if (cancelled) {
            bitmap.close()
            return
          }
          store.current.get(r.id)?.bitmap.close()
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
      for (const t of store.current.values()) t.bitmap.close()
      store.current.clear()
    },
    [],
  )

  const out = new Map<string, ImageBitmap>()
  for (const [id, t] of store.current) out.set(id, t.bitmap)
  return out
}
