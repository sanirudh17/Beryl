// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Native Agentation / React Grab-inspired element grabber for coding agents.
 * Captures the selected layer's stable id, semantic ancestor path, bounding box, key styles,
 * and text snippet as a compact chip attached to the AgentDock composer AND copied to the
 * clipboard for external coding agents.
 */

import { create } from 'zustand'
import { useDoc } from '../doc/store'
import { toBox } from '../doc/types'
import { localRect } from './measure'
import { useSel } from './selection'

export interface GrabbedElement {
  id: string
  name: string
  tag: string
  frameId: string
  frameName: string
  path: string
  box: string
  styles: string
  text: string
  markdown: string
  /** A cropped screenshot of the layer, PNG base64 (design-mode picks, desktop only). */
  crop?: string
}

interface GrabState {
  chips: GrabbedElement[]
  add: (el: GrabbedElement) => void
  remove: (id: string) => void
  clear: () => void
}

export const useGrab = create<GrabState>((set) => ({
  chips: [],
  add: (el) =>
    set((s) => ({
      chips: [...s.chips.filter((c) => c.id !== el.id), el],
    })),
  remove: (id) => set((s) => ({ chips: s.chips.filter((c) => c.id !== id) })),
  clear: () => set({ chips: [] }),
}))

const KEY_STYLE_PROPS = new Set([
  'display',
  'flex-direction',
  'grid-template-columns',
  'gap',
  'padding',
  'width',
  'height',
  'background',
  'background-color',
  'color',
  'font-family',
  'font-size',
  'font-weight',
  'line-height',
  'border',
  'border-radius',
  'backdrop-filter',
])

export function captureElement(id: string): GrabbedElement | null {
  const { nodes, project, pages, pageId } = useDoc.getState()
  const node = nodes.get(id)
  if (!node) return null

  const frameId = node.root ?? node.id
  const frameNode = nodes.get(frameId)
  const frameName = frameNode?.name ?? 'Frame'
  const pageName = pages.find((p) => p.id === pageId)?.name ?? 'Page'

  // Build semantic path from frame root down to the selected node.
  const chain: string[] = []
  let cur: typeof node | undefined = node
  let guard = 0
  while (cur && guard++ < 24) {
    const label = cur.name ? `${cur.name} (${cur.tag})` : cur.tag
    chain.unshift(label)
    cur = cur.parent ? nodes.get(cur.parent) : undefined
  }
  const path = chain.join(' > ')

  const rect = node.frame ? toBox(node.frame) : localRect(frameId, id)
  const box = rect
    ? `${Math.round(rect.w)}×${Math.round(rect.h)} at (${Math.round(rect.x)}, ${Math.round(rect.y)})`
    : 'auto'

  const stylePairs = node.style
    .filter(([k]) => KEY_STYLE_PROPS.has(k.toLowerCase()))
    .slice(0, 12)
    .map(([k, v]) => `${k}: ${v}`)
  const styles = stylePairs.join('; ')

  const text = node.text
    .map((r) => r.text)
    .join('')
    .trim()
    .slice(0, 120)

  const name = node.name ?? (text ? `"${text.slice(0, 24)}"` : `<${node.tag}>`)
  const lines = [
    `<beryl_element id="${id}" frame="${frameId}" page="${pageName}" project="${project?.name ?? 'Beryl'}">`,
    `Path: ${path}`,
    `Box: ${box}`,
    styles ? `Styles: ${styles}` : null,
    text ? `Text: ${JSON.stringify(text)}` : null,
    `</beryl_element>`,
  ].filter(Boolean)

  return {
    id,
    name,
    tag: node.tag,
    frameId,
    frameName,
    path,
    box,
    styles,
    text,
    markdown: lines.join('\n'),
  }
}

/** Grabs the current canvas selection into AgentDock chips and copies the handoff block. */
export function grabSelection(): GrabbedElement[] {
  const ids = useSel.getState().ids
  const grabbed: GrabbedElement[] = []
  for (const id of ids) {
    const el = captureElement(id)
    if (el) {
      useGrab.getState().add(el)
      grabbed.push(el)
    }
  }
  if (grabbed.length > 0) {
    const block = grabbed.map((g) => g.markdown).join('\n\n')
    try {
      void navigator.clipboard.writeText(block)
    } catch {}
    useDoc
      .getState()
      .say(
        grabbed.length === 1 ? `Grabbed ${grabbed[0]?.name} for agent` : `Grabbed ${grabbed.length} layers for agent`,
        'info',
      )
  }
  return grabbed
}

/** The longest side of a pick's cropped screenshot, in pixels. */
const CROP_MAX = 320

/**
 * Design mode (BUILD §6, Gui): the selection becomes numbered picks in the dock, each with its
 * id, name, path, box, key styles, a compact HTML excerpt and a cropped screenshot, and the dock
 * opens. Crops are rendered once per frame in the hidden render window.
 */
export async function pickSelection(): Promise<void> {
  const ids = useSel.getState().ids
  if (ids.length === 0) return
  const picked: GrabbedElement[] = []
  for (const id of ids.slice(0, 12)) {
    const el = captureElement(id)
    if (el) {
      useGrab.getState().add(el)
      picked.push(el)
    }
  }
  if (picked.length === 0) return
  const { useSettings } = await import('../state/settings')
  useSettings.getState().update((st) => ({
    ...st,
    panels: { ...st.panels, dock: { ...st.panels.dock, open: true } },
  }))
  const { inTauri } = await import('../state/settings')
  if (!inTauri) return
  const { backend } = await import('../doc/backend')
  const { renderFrame } = await import('./render')
  const { project, pageId } = useDoc.getState()
  const shots = new Map<string, Promise<ImageBitmap | null>>()
  for (const el of picked) {
    if (!shots.has(el.frameId))
      shots.set(
        el.frameId,
        renderFrame(el.frameId, 1)
          .then((b) => createImageBitmap(b))
          .catch(() => null),
      )
  }
  await Promise.all(
    picked.map(async (el) => {
      let html = ''
      if (project && pageId) html = await backend.html(project.id, pageId, el.id, false).catch(() => '')
      const excerpt = html.replace(/\s+/g, ' ').trim().slice(0, 600)
      const bmp = await shots.get(el.frameId)
      const node = useDoc.getState().nodes.get(el.id)
      const r = node?.frame ? { x: 0, y: 0, w: bmp?.width ?? 0, h: bmp?.height ?? 0 } : localRect(el.frameId, el.id)
      let crop: string | undefined
      if (bmp && r && r.w >= 1 && r.h >= 1) {
        const k = Math.min(1, CROP_MAX / Math.max(r.w, r.h))
        const c = document.createElement('canvas')
        c.width = Math.max(1, Math.round(r.w * k))
        c.height = Math.max(1, Math.round(r.h * k))
        c.getContext('2d')?.drawImage(bmp, r.x, r.y, r.w, r.h, 0, 0, c.width, c.height)
        crop = c.toDataURL('image/png').split(',')[1]
      }
      const markdown = excerpt
        ? el.markdown.replace('</beryl_element>', `HTML: ${excerpt}${html.length > 600 ? '…' : ''}\n</beryl_element>`)
        : el.markdown
      useGrab.setState((st) => ({ chips: st.chips.map((c) => (c.id === el.id ? { ...c, crop, markdown } : c)) }))
    }),
  )
}
