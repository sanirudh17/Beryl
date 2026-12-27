// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Copy, cut and paste on the canvas (Ctrl+C / Ctrl+X / Ctrl+V).
 *
 * The browser's own copy, cut and paste events carry the data, so no clipboard permission is
 * asked. Copies go out as HTML (and the same text), so a layer pastes into other apps as markup;
 * Beryl keeps a richer copy for itself (frames with their box and styles). Pasting HTML copied
 * elsewhere drops it into the design; plain text becomes a paragraph; a picture becomes an image
 * layer (importing.ts).
 */

import type { Position } from '../bindings'
import { backend } from '../doc/backend'
import { frameBox, useDoc } from '../doc/store'
import { useUi } from '../state/ui'
import { onHome } from '../state/workspace'
import {
  byFrame,
  cloneFrame,
  copyChildrenHtml,
  deleteSelection,
  type FrameCopy,
  frameLinks,
  viewport,
} from './commands'
import {
  importCapturedPage,
  importFigmaClipboardHtml,
  importFiles,
  isCapturedPage,
  isFigmaClipboardHtml,
  pictureFiles,
} from './importing'
import { useSel } from './selection'

type Item =
  | ({ kind: 'frame'; box: { x: number; y: number; w: number; h: number } } & FrameCopy)
  | { kind: 'layer'; id: string; html: string }

/** Beryl's own last copy, matched to the clipboard by its text. */
let clip: { text: string; items: Item[]; pastes: number } | null = null
/** A copy still being gathered; a paste right after it waits for it. */
let copying: Promise<void> | null = null

function isTyping(t: EventTarget | null) {
  const el = t as HTMLElement | null
  return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable)
}

async function copy(cut: boolean) {
  const doc = useDoc.getState()
  const { project, pageId, nodes } = doc
  const ids = useSel.getState().ids
  if (!project || !pageId || !ids.length) return
  const { frames, els } = byFrame(ids)
  const items: Item[] = []
  const text: string[] = []
  for (const f of frames) {
    const n = nodes.get(f)
    if (!n) continue
    const html = await copyChildrenHtml(f)
    items.push({ kind: 'frame', box: frameBox(n), name: n.name ?? 'Frame', style: n.style, html, ...frameLinks(n) })
    text.push(await backend.html(project.id, pageId, f, false))
  }
  for (const [f, list] of els) {
    if (frames.includes(f)) continue
    for (const id of list) {
      items.push({ kind: 'layer', id, html: await backend.html(project.id, pageId, id, true) })
      text.push(await backend.html(project.id, pageId, id, false))
    }
  }
  if (!items.length) return
  const out = text.join('\n')
  clip = { text: out, items, pastes: 0 }
  try {
    await navigator.clipboard.write([
      new ClipboardItem({
        'text/html': new Blob([out], { type: 'text/html' }),
        'text/plain': new Blob([out], { type: 'text/plain' }),
      }),
    ])
  } catch {
    // The internal copy still pastes inside Beryl.
  }
  if (cut) await deleteSelection()
  else doc.say(items.length === 1 ? 'Copied' : `Copied ${items.length} layers`)
}

const escapeHtml = (s: string) => s.replace(/[&<>]/g, (c) => (c === '&' ? '&amp;' : c === '<' ? '&lt;' : '&gt;'))

/** HTML pasted from elsewhere: the fragment only, without the clipboard's wrapper. */
function fragment(html: string): string {
  const m = html.match(/<!--StartFragment-->([\s\S]*?)<!--EndFragment-->/)
  const body = m?.[1] ?? html.match(/<body[^>]*>([\s\S]*)<\/body>/i)?.[1] ?? html
  return body.replace(/<meta[^>]*>/gi, '').trim()
}

/** Where pasted layers go: into a selected frame, after a selected layer, else where they came from. */
function placeFor(sourceId: string | null): { frame: string; parent: string; position: Position } | null {
  const { nodes, children } = useDoc.getState()
  const sel = useSel.getState().ids
  const target = sel.length === 1 ? nodes.get(sel[0] ?? '') : undefined
  if (target) {
    if (target.kind === 'frame' && !target.parent) return { frame: target.id, parent: target.id, position: 'last' }
    if (target.parent && target.root)
      return { frame: target.root, parent: target.parent, position: { after: target.id } }
  }
  const src = sourceId ? nodes.get(sourceId) : undefined
  if (src?.parent && src.root) return { frame: src.root, parent: src.parent, position: { after: src.id } }
  // The frame nearest the middle of the view.
  const { zoom, panX, panY } = useUi.getState()
  const cx = (viewport.width / 2 - panX) / zoom
  const cy = (viewport.height / 2 - panY) / zoom
  let best: string | null = null
  let dist = Number.POSITIVE_INFINITY
  for (const f of children.get('') ?? []) {
    const b = frameBox(nodes.get(f))
    const d = Math.hypot(b.x + b.w / 2 - cx, b.y + b.h / 2 - cy)
    if (d < dist) {
      dist = d
      best = f
    }
  }
  return best ? { frame: best, parent: best, position: 'last' } : null
}

/** Selects what a paste made once its layers have arrived from the engine. */
function selectWhenShown(ids: string[]) {
  const start = performance.now()
  const tick = () => {
    const { nodes } = useDoc.getState()
    const top = ids.filter((id) => {
      const n = nodes.get(id)
      return n && !(n.parent && ids.includes(n.parent))
    })
    if (top.length || performance.now() - start > 500) useSel.getState().set(top)
    else requestAnimationFrame(tick)
  }
  tick()
}

export async function pasteLayers(html: string, sourceId: string | null) {
  const doc = useDoc.getState()
  const place = placeFor(sourceId)
  if (!place) {
    // An empty page: the paste gets a frame of its own.
    const { zoom, panX, panY } = useUi.getState()
    const id = await cloneFrame(
      { name: 'Pasted', style: [], html },
      { x: (viewport.width / 2 - panX) / zoom - 360, y: (viewport.height / 2 - panY) / zoom - 240, w: 720, h: 480 },
    )
    if (id) useSel.getState().set([id])
    return
  }
  const r = await doc.ops(place.frame, [{ op: 'insert_html', parent: place.parent, html, position: place.position }])
  if (r?.created.length) selectWhenShown(r.created)
}

/** Clipboards may change line endings on the way through. */
const same = (a: string, b: string) => a.replace(/\r\n/g, '\n').trim() === b.replace(/\r\n/g, '\n').trim()

async function paste(html: string | null, text: string | null) {
  const doc = useDoc.getState()
  if (!doc.project || !doc.pageId) return
  await copying
  // Ours when the clipboard holds what we copied, or nothing (the system write failed or lags).
  const empty = !text?.trim() && !html?.trim()
  if (clip && (empty || (text !== null && same(text, clip.text)))) {
    const n = ++clip.pastes
    const made: string[] = []
    for (const it of clip.items) {
      if (it.kind === 'frame') {
        // Each paste of a frame lands one step further right.
        const id = await cloneFrame(it, { ...it.box, x: it.box.x + (it.box.w + 80) * n })
        if (id) made.push(id)
      } else {
        await pasteLayers(it.html, it.id)
      }
    }
    if (made.length) useSel.getState().set(made)
    return
  }
  if (text && isCapturedPage(text)) return importCapturedPage(text)
  if (html && isFigmaClipboardHtml(html)) {
    return importFigmaClipboardHtml(html)
  }
  if (html?.trim()) return pasteLayers(fragment(html), null)
  if (text?.trim()) {
    const t = text.trim()
    return pasteLayers(t.startsWith('<') ? t : `<p>${escapeHtml(t).replace(/\n/g, '<br>')}</p>`, null)
  }
}

/** Listens for copy, cut and paste while the canvas shows. */
export function installClipboard(): () => void {
  const skip = (e: ClipboardEvent) => {
    const ui = useUi.getState()
    return isTyping(e.target) || ui.settingsOpen || ui.paletteOpen || !!useSel.getState().editing || onHome()
  }
  const onCopy = (e: ClipboardEvent) => {
    if (skip(e) || !useSel.getState().ids.length) return
    e.preventDefault()
    const mine = copy(e.type === 'cut').finally(() => {
      if (copying === mine) copying = null
    })
    copying = mine
  }
  const onPaste = (e: ClipboardEvent) => {
    if (skip(e)) return
    e.preventDefault()
    // Pressed before the copy was done: the clipboard still holds what was there before it.
    if (copying) {
      void paste(null, null)
      return
    }
    // A picture on the clipboard (a screenshot, a copied image file) becomes an image layer (D-174).
    const pics = pictureFiles(e.clipboardData?.files)
    if (pics.length) {
      void importFiles(pics)
      return
    }
    void paste(e.clipboardData?.getData('text/html') ?? null, e.clipboardData?.getData('text/plain') ?? null)
  }
  document.addEventListener('copy', onCopy)
  document.addEventListener('cut', onCopy)
  document.addEventListener('paste', onPaste)
  return () => {
    document.removeEventListener('copy', onCopy)
    document.removeEventListener('cut', onCopy)
    document.removeEventListener('paste', onPaste)
  }
}
