// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Project thumbnails for the home screen: the first frame of the page being worked on, rendered
 * off screen (D-085) and saved into the project folder. Taken a few seconds after edits settle
 * (at most once a minute) and when a tab is left. Desktop only.
 */

import { useEffect } from 'react'
import { backend } from '../doc/backend'
import { frameBox, useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { leaving } from '../state/workspace'

const SETTLE_MS = 6_000
const MIN_GAP_MS = 60_000
/** Thumbnails are drawn at most this wide, in pixels. */
const WIDTH = 640

const last = new Map<string, { at: number; edits: number }>()

async function capture(force = false) {
  const { project, children, nodes, edits } = useDoc.getState()
  const frame = children.get('')?.[0]
  if (!project || !frame) return
  const prev = last.get(project.id)
  if (prev && prev.edits === edits) return
  if (!force && prev && Date.now() - prev.at < MIN_GAP_MS) return
  last.set(project.id, { at: Date.now(), edits })
  const box = frameBox(nodes.get(frame))
  if (box.w < 1 || box.h < 1) return
  try {
    const { renderFrame } = await import('../canvas/render')
    const png = await renderFrame(frame, Math.min(1, WIDTH / box.w))
    await backend.setThumbnail(project.id, new Uint8Array(await png.arrayBuffer()))
  } catch {
    // A thumbnail is a nicety: never interrupt work for one.
  }
}

export function useThumbnails() {
  useEffect(() => {
    if (!inTauri) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const unsub = useDoc.subscribe((d, prev) => {
      if (d.edits === prev.edits) return
      clearTimeout(timer)
      timer = setTimeout(() => void capture(), SETTLE_MS)
    })
    const onLeave = () => capture(true)
    leaving.add(onLeave)
    return () => {
      clearTimeout(timer)
      unsub()
      leaving.delete(onLeave)
    }
  }, [])
}
