// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Import on the canvas (step 13, D-174): pictures and SVG from the Import menu, a paste or a
 * drop, and web pages. Pictures become project assets (`beryl-asset:`); SVG stays editable
 * markup (sanitized in Rust); a web page arrives as editable layers. Everything is placed
 * through the ordinary edit path, so Undo takes it back.
 */

import { commands, type Imported, type ImportReport, type WebImport } from '../bindings'
import { frameBox, useDoc } from '../doc/store'
import { useImportReport } from '../shell/importReportStore'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { pasteLayers } from './clipboard'
import { cloneFrame, viewport, zoomToSelection } from './commands'
import { useSel } from './selection'

const PICTURE = /^image\/(png|jpe?g|webp|gif|avif|svg\+xml)$/
const PICTURE_EXT = /\.(png|jpe?g|webp|gif|avif|svg)$/i
const DESIGN_EXT = /\.(fig|pen|sketch)$/i

/** The files of a drop or paste that are pictures or SVG. */
export function pictureFiles(list: FileList | File[] | null | undefined): File[] {
  return [...(list ?? [])].filter((f) => PICTURE.test(f.type) || PICTURE_EXT.test(f.name))
}

/** The files of a drop that are Figma (`.fig`), `.pen`, or `.sketch` documents. */
export function designFiles(list: FileList | File[] | null | undefined): File[] {
  return [...(list ?? [])].filter((f) => DESIGN_EXT.test(f.name))
}

/** True when clipboard `text/html` carries Figma's `(figmeta)` + `(figma)` markers. */
export function isFigmaClipboardHtml(html: string | null | undefined): boolean {
  return !!html && html.includes('(figmeta)') && html.includes('(figma)')
}

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => `&${{ '&': 'amp', '<': 'lt', '>': 'gt', '"': 'quot' }[c]};`)

/** Pictures land at their own size, no wider than this (a phone screenshot, a hero photo). */
const MAX_W = 960

function size(it: Imported): { w: number; h: number } {
  const w0 = it.width ?? 0
  const h0 = it.height ?? 0
  if (w0 > 0 && h0 > 0) {
    const k = Math.min(1, MAX_W / w0)
    return { w: Math.round(w0 * k), h: Math.round(h0 * k) }
  }
  return { w: 320, h: 240 }
}

/** The markup of one imported item: an <img> for a picture, the SVG itself otherwise. */
export function importedHtml(it: Imported): string {
  const name = esc(it.name)
  if (it.svg) {
    // The SVG keeps its own size; a name makes it findable in the layers panel.
    return it.svg.replace(/^\s*<svg\b/i, `<svg data-b-name="${name}"`)
  }
  const { w, h } = size(it)
  return `<img data-b-name="${name}" src="${esc(it.url)}" alt="${name}" style="display: block; width: ${w}px; height: ${h}px; max-width: 100%; object-fit: cover">`
}

/**
 * Outside the desktop app there is no Rust sanitizer, so SVG is cleaned here: no scripts,
 * foreign HTML, event handlers or script URLs.
 */
export function cleanSvg(text: string): string | null {
  const doc = new DOMParser().parseFromString(text, 'image/svg+xml')
  const root = doc.documentElement
  if (root.nodeName.toLowerCase() !== 'svg' || doc.querySelector('parsererror')) return null
  for (const el of [...root.querySelectorAll('script, foreignObject')]) el.remove()
  for (const el of [root, ...root.querySelectorAll('*')]) {
    for (const a of [...el.attributes]) {
      const v = a.value.trim().toLowerCase()
      if (
        a.name.toLowerCase().startsWith('on') ||
        ((a.name === 'href' || a.name.endsWith(':href')) && v.startsWith('javascript:'))
      )
        el.removeAttribute(a.name)
    }
  }
  return new XMLSerializer().serializeToString(root)
}

/** Outside the desktop app (the browser preview) pictures come in as data, not assets. */
async function previewImport(file: File): Promise<Imported> {
  const name = file.name.replace(/\.[^.]+$/, '') || 'Image'
  if (file.type === 'image/svg+xml' || /\.svg$/i.test(file.name)) {
    const svg = cleanSvg(await file.text())
    if (!svg) throw new Error('not an SVG')
    return { name, url: '', width: null, height: null, svg, dropped: [] }
  }
  const url = await new Promise<string>((res, rej) => {
    const r = new FileReader()
    r.onload = () => res(String(r.result))
    r.onerror = () => rej(r.error)
    r.readAsDataURL(file)
  })
  const img = new Image()
  img.src = url
  await img.decode().catch(() => undefined)
  return { name, url, width: img.naturalWidth || null, height: img.naturalHeight || null, svg: null, dropped: [] }
}

async function fileToImported(project: string, file: File): Promise<Imported> {
  if (!inTauri) return previewImport(file)
  const data = await new Promise<string>((res, rej) => {
    const r = new FileReader()
    r.onload = () => res(String(r.result).split(',')[1] ?? '')
    r.onerror = () => rej(r.error)
    r.readAsDataURL(file)
  })
  return commands.importImageData(project, file.name || 'Pasted image', file.type || null, data)
}

/** The top-level frame whose box holds the world point, if any. */
function frameAt(p: { x: number; y: number }): string | null {
  const { nodes, children } = useDoc.getState()
  const list = [...(children.get('') ?? [])].reverse()
  for (const id of list) {
    const b = frameBox(nodes.get(id))
    if (p.x >= b.x && p.x <= b.x + b.w && p.y >= b.y && p.y <= b.y + b.h) return id
  }
  return null
}

/**
 * Places imported items. With a world point: into the frame under it, or each as a frame of its
 * own there. Without: where a paste goes (into the selected frame, or the one in view).
 */
export async function placeImported(items: Imported[], at?: { x: number; y: number }): Promise<void> {
  if (!items.length) return
  const doc = useDoc.getState()
  const target = at ? frameAt(at) : null
  if (at && !target) {
    // Empty canvas: a frame per picture, side by side from the drop point.
    let x = at.x
    const made: string[] = []
    for (const it of items) {
      const { w, h } = it.svg ? { w: 320, h: 320 } : size(it)
      const id = await cloneFrame(
        { name: it.name, style: [['background', 'transparent']], html: importedHtml(it) },
        { x, y: at.y, w, h },
      )
      if (id) made.push(id)
      x += w + 40
    }
    if (made.length) useSel.getState().set(made)
  } else if (target) {
    useSel.getState().set([target])
    await pasteLayers(items.map(importedHtml).join(''), null)
  } else {
    await pasteLayers(items.map(importedHtml).join(''), null)
  }
  const dropped = items.flatMap((i) => i.dropped)
  doc.say(
    dropped.length
      ? `Imported ${items.length === 1 ? items[0]?.name : `${items.length} images`}; removed from SVG: ${[...new Set(dropped)].join(', ')}`
      : items.length === 1
        ? `Imported ${items[0]?.name}`
        : `Imported ${items.length} images`,
  )
}

/** Files from a drop or a paste. */
export async function importFiles(files: File[], at?: { x: number; y: number }): Promise<void> {
  const project = useDoc.getState().project?.id
  if (!project || !files.length) return
  const items: Imported[] = []
  const failed: string[] = []
  for (const f of files) {
    try {
      items.push(await fileToImported(project, f))
    } catch (e) {
      failed.push(`${f.name}: ${e instanceof Error ? e.message : String(e)}`)
    }
  }
  await placeImported(items, at)
  if (failed.length) useDoc.getState().say(`Could not import ${failed.join('; ')}`)
}

/** Import menu → Image or SVG: the system file picker, then placed like a paste. */
export async function importPicked(): Promise<void> {
  const project = useDoc.getState().project?.id
  if (!project || !inTauri) return
  try {
    const r = await commands.importImages(project, null)
    if (r.cancelled) return
    await placeImported(r.items)
    if (r.failed.length) useDoc.getState().say(`Could not import ${r.failed.join('; ')}`)
  } catch (e) {
    useDoc.getState().say(`Import failed: ${e instanceof Error ? e.message : String(e)}`)
  }
}

/** A web page read into layers, as a new frame right of the page's frames. Returns its id. */
export async function placeWebpage(w: WebImport): Promise<string | null> {
  const { nodes, children } = useDoc.getState()
  let right = Number.NEGATIVE_INFINITY
  let top = Number.POSITIVE_INFINITY
  for (const id of children.get('') ?? []) {
    const b = frameBox(nodes.get(id))
    right = Math.max(right, b.x + b.w)
    top = Math.min(top, b.y)
  }
  const box = {
    x: Number.isFinite(right) ? right + 120 : 0,
    y: Number.isFinite(top) ? top : 0,
    w: Math.max(1, Math.round(w.width ?? 0)),
    h: Math.max(1, Math.round(w.height ?? 0)),
  }
  const name = w.title || new URL(w.url).host
  const id = await cloneFrame({ name, style: [], html: w.html }, box)
  if (id) {
    useSel.getState().set([id])
    // Bring it into view.
    const { zoom } = useUi.getState()
    const z = Math.min(zoom, (viewport.width - 160) / box.w, 1)
    useUi.getState().setView({
      zoom: z,
      panX: viewport.width / 2 - (box.x + box.w / 2) * z,
      panY: viewport.top + 40 - box.y * z,
    })
  }
  return id
}

function finishDesignImport(rep: ImportReport) {
  const doc = useDoc.getState()
  if (rep.frameIds.length) {
    // Wait a tick for DocPatch frames to arrive in the store before selecting & framing them.
    const start = performance.now()
    const select = () => {
      const { nodes } = useDoc.getState()
      const ready = rep.frameIds.filter((id) => nodes.has(id))
      if (ready.length || performance.now() - start > 600) {
        if (ready.length) {
          useSel.getState().set(ready)
          requestAnimationFrame(() => zoomToSelection())
        }
      } else {
        requestAnimationFrame(select)
      }
    }
    select()
  }
  useImportReport.getState().show(rep)
  const total = rep.exact + rep.approximated + rep.rasterized + rep.failed
  doc.say(`Imported ${rep.source} (${total} ${total === 1 ? 'layer' : 'layers'}, ${rep.exact} exact)`)
}

/** Import menu → Figma, .pen or .sketch… */
export async function importDesignPicked(): Promise<void> {
  const { project, pageId } = useDoc.getState()
  if (!project || !pageId || !inTauri) return
  try {
    const r = await commands.importDesignFile(project.id, pageId, null)
    if (r.cancelled) return
    const last = r.reports[r.reports.length - 1]
    if (last) finishDesignImport(last)
    if (r.failed.length) useDoc.getState().say(`Could not import ${r.failed.join('; ')}`, 'error')
  } catch (e) {
    useDoc.getState().say(`Import failed: ${e instanceof Error ? e.message : String(e)}`, 'error')
  }
}

/** Dropped `.fig`, `.pen`, or `.sketch` files on the canvas. */
export async function importDesignFiles(files: File[]): Promise<void> {
  const { project, pageId } = useDoc.getState()
  if (!project || !pageId || !files.length || !inTauri) return
  const failed: string[] = []
  let last: ImportReport | null = null
  for (const f of files) {
    try {
      const data = await new Promise<string>((res, rej) => {
        const reader = new FileReader()
        reader.onload = () => res(String(reader.result).split(',')[1] ?? '')
        reader.onerror = () => rej(reader.error)
        reader.readAsDataURL(f)
      })
      last = await commands.importDesignBytes(project.id, pageId, f.name, data)
    } catch (e) {
      failed.push(`${f.name}: ${e instanceof Error ? e.message : String(e)}`)
    }
  }
  if (last) finishDesignImport(last)
  if (failed.length) useDoc.getState().say(`Could not import ${failed.join('; ')}`, 'error')
}

/** A page copied by the Chrome extension: its text starts with this (D-253). */
export const isCapturedPage = (text: string | null) => !!text?.trimStart().startsWith('<!--beryl-page ')

/** Places a page copied by the Chrome extension as a new frame. */
export async function importCapturedPage(text: string): Promise<void> {
  const { project, say } = useDoc.getState()
  if (!project) return
  if (!inTauri) return say('Pages from Chrome paste in the desktop app', 'error')
  try {
    const w = await commands.importCapturedPage(project.id, text)
    await placeWebpage(w)
    say(`Placed ${w.title || w.url || 'the page'}${w.notes.length ? `. ${w.notes[0]}` : ''}`)
  } catch (e) {
    say(e instanceof Error ? e.message : String(e), 'error')
  }
}

/** Pasted Figma clipboard HTML (`(figmeta)` + `(figma)`). */
export async function importFigmaClipboardHtml(html: string): Promise<void> {
  const { project, pageId } = useDoc.getState()
  if (!project || !pageId || !inTauri) return
  try {
    const rep = await commands.importFigmaClipboard(project.id, pageId, html)
    finishDesignImport(rep)
  } catch (e) {
    useDoc.getState().say(`Figma paste failed: ${e instanceof Error ? e.message : String(e)}`, 'error')
  }
}

/** Copy selected frames (or all frames on the page) to clipboard in Figma's native format + SVG fallback. */
export async function copySelectionForFigma(): Promise<void> {
  const doc = useDoc.getState()
  const { project, pageId } = doc
  if (!project || !pageId || !inTauri) {
    doc.say('Copy for Figma runs in the desktop app', 'error')
    return
  }
  try {
    const ids = useSel.getState().ids
    const res = await commands.copyForFigma(project.id, pageId, ids)
    const items: Record<string, Blob> = {
      'text/html': new Blob([res.html], { type: 'text/html' }),
    }
    if (res.svg) {
      items['text/plain'] = new Blob([res.svg], { type: 'text/plain' })
    }
    await navigator.clipboard.write([new ClipboardItem(items)])
    const rast = res.report.rasterized.length
    doc.say(
      `Copied ${res.frames === 1 ? 'frame' : `${res.frames} frames`} for Figma${rast > 0 ? ` (${rast} rasterized)` : ''}`,
    )
  } catch (e) {
    doc.say(`Copy for Figma failed: ${e instanceof Error ? e.message : String(e)}`, 'error')
  }
}
