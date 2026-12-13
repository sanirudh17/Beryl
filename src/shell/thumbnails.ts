// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Project thumbnails for the home screen: a miniature of the page being worked on, every top-level
 * frame in place (up to MAX_FRAMES), rendered off screen (D-085) onto a transparent sheet; the
 * card draws the canvas ground and dot grid under it (D-119). Taken when a page opens, a few
 * seconds after edits settle (at most once a minute) and when a tab is left. Desktop only.
 */

import { useEffect } from 'react'
import { commands } from '../bindings'
import { backend } from '../doc/backend'
import { frameBox, useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { useWorkspace } from '../state/workspace'

const SETTLE_MS = 6_000
// Nothing is taken when a tab is left (D-204): a switch never waits on a picture, so the picture
// is kept fresh while editing instead.
const MIN_GAP_MS = 20_000
/** Thumbnails are drawn at most this big, in pixels. */
const WIDTH = 640
const HEIGHT = 400
const MAX_FRAMES = 8

const last = new Map<string, { at: number; edits: number }>()

/**
 * Takes the thumbnail in two parts (D-203): the frames' documents are built from the open page
 * now, and drawing them happens afterwards. Leaving a tab waits only for the first part (fast);
 * before, a tab switch after any edit waited for up to eight frames to be rendered.
 */
async function capture(force = false): Promise<(() => Promise<void>) | undefined> {
  const { project, children, nodes, edits } = useDoc.getState()
  const frames = (children.get('') ?? []).slice(0, MAX_FRAMES)
  if (!project || !frames.length) return
  const prev = last.get(project.id)
  if (prev && prev.edits === edits) return
  if (!force && prev && Date.now() - prev.at < MIN_GAP_MS) return
  last.set(project.id, { at: Date.now(), edits })
  const boxes = frames.map((id) => ({ id, ...frameBox(nodes.get(id)) })).filter((b) => b.w >= 1 && b.h >= 1)
  if (!boxes.length) return
  const x0 = Math.min(...boxes.map((b) => b.x))
  const y0 = Math.min(...boxes.map((b) => b.y))
  const bw = Math.max(...boxes.map((b) => b.x + b.w)) - x0
  const bh = Math.max(...boxes.map((b) => b.y + b.h)) - y0
  const scale = Math.min(1, WIDTH / bw, HEIGHT / bh)
  let docs: { html: string; w: number; h: number }[]
  try {
    const { frameDocument } = await import('../canvas/render')
    docs = await Promise.all(boxes.map((b) => frameDocument(b.id)))
  } catch {
    return
  }
  return async () => {
    try {
      const sheet = new OffscreenCanvas(Math.ceil(bw * scale), Math.ceil(bh * scale))
      const g = sheet.getContext('2d')
      if (!g) return
      for (const [i, b] of boxes.entries()) {
        const d = docs[i]
        if (!d) continue
        const png = await commands.renderHtml(d.html, d.w, d.h, scale)
        const bitmap = await createImageBitmap(new Blob([new Uint8Array(png)], { type: 'image/png' }))
        g.drawImage(bitmap, (b.x - x0) * scale, (b.y - y0) * scale, b.w * scale, b.h * scale)
        bitmap.close()
      }
      const png = await sheet.convertToBlob({ type: 'image/png' })
      await backend.setThumbnail(project.id, new Uint8Array(await png.arrayBuffer()))
      // The home screen shows the new picture if it is open by now.
      if (useWorkspace.getState().activeId === null) void useWorkspace.getState().refreshRecent()
    } catch {
      // A thumbnail is a nicety: never interrupt work for one.
    }
  }
}

export function useThumbnails() {
  useEffect(() => {
    if (!inTauri) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const unsub = useDoc.subscribe((d, prev) => {
      // A page that opens gets its picture soon (projects made by agents may never have had one);
      // edits refresh it once they settle.
      const opened = d.pageId !== prev.pageId && d.pageId
      if (!opened && d.edits === prev.edits) return
      clearTimeout(timer)
      timer = setTimeout(() => void capture().then((draw) => draw?.()), opened ? 2_500 : SETTLE_MS)
    })
    return () => {
      clearTimeout(timer)
      unsub()
    }
  }, [])
}
