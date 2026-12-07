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
