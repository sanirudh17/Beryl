// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Render requests: a frame to a PNG, off screen (BUILD §14 step 3). The document sent to the
 * render window is static and self-contained: the frame's HTML from the engine, the frame base
 * styles, and the library fonts it names as data: URLs. No scripts, no network.
 */

import { commands } from '../bindings'
import { materialsFor } from '../design/materials'
import { responsiveCss } from '../design/responsive'
import { useDesign, usedTokenFamilies } from '../design/system'
import { backend } from '../doc/backend'
import { frameBox, useDoc } from '../doc/store'
import type { NodeData } from '../doc/types'
import { DEFAULT_FONT, faceBytes, familiesIn, fontByFamily } from './fonts'
import { useMeasure } from './measure'
import { BASE_CSS } from './runtime'

const CSP = "default-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:"

function dataUrl(buf: ArrayBuffer, type: string): string {
  const bytes = new Uint8Array(buf)
  let bin = ''
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return `data:${type};base64,${btoa(bin)}`
}

/** Library faces as text, made once per session: every picture of a frame carries them. */
const faceText = new Map<string, Promise<string>>()
function faceUrl(url: string): Promise<string> {
  if (url.startsWith('data:')) return Promise.resolve(url)
  let p = faceText.get(url)
  if (!p) {
    p = faceBytes(url).then((b) => dataUrl(b, 'font/woff2'))
    p.catch(() => faceText.delete(url))
    faceText.set(url, p)
  }
  return p
}

/** The @font-face rules for the library families an HTML string names (plus the default). */
async function fontFaces(html: string): Promise<string> {
  const want = new Set<string>([DEFAULT_FONT])
  for (const m of html.matchAll(/font(?:-family)?:\s*([^;"]+)/g)) for (const f of familiesIn(m[1] ?? '')) want.add(f)
  const rules: string[] = []
  for (const family of want) {
    const font = fontByFamily(family)
    if (!font) continue
    for (const face of font.faces) {
      const src = await faceUrl(face.url)
      rules.push(
        `@font-face{font-family:"${font.family}";src:url(${src}) format("woff2");font-weight:${face.weight};font-style:${face.style};font-display:block}`,
      )
    }
  }
  return rules.join('')
}

/** Every animation at its end, transitions skipped: captures never catch motion midway (D-160). */
const SETTLED =
  '*,*::before,*::after{animation-delay:-60s!important;animation-play-state:paused!important;transition:none!important}'

function subtree(nodes: Map<string, NodeData>, children: Map<string, string[]>, root: string): NodeData[] {
  const out: NodeData[] = []
  const stack = [root]
  while (stack.length) {
    const id = stack.pop() as string
    const n = nodes.get(id)
    if (!n) continue
    out.push(n)
    const kids = children.get(id)
    if (kids) for (let i = kids.length - 1; i >= 0; i--) stack.push(kids[i] as string)
  }
  return out
}

/** A frame as one static document, ready for the render window or an export. */
export async function frameDocument(
  frameId: string,
  opts: { still?: boolean; meta?: boolean } = {},
): Promise<{ html: string; w: number; h: number }> {
  const { project, pageId, nodes, children } = useDoc.getState()
  if (!project || !pageId) throw new Error('no document open')
  const box = frameBox(nodes.get(frameId))
  const body = await backend.html(project.id, pageId, frameId, opts.meta ?? false)
  const system = useDesign.getState().byProject[project.id]
  const tokens = system?.css ?? ''
  const sub = subtree(nodes, children, frameId)
  const fonts = await fontFaces(
    body +
      usedTokenFamilies(sub, system?.tokens ?? [])
        .map((f) => ` font-family: ${f};`)
        .join(''),
  )
  const responsive = responsiveCss(sub)
  // Materials as drawn on the canvas (D-165), at the layers' measured sizes.
  const mats = await materialsFor(sub, useMeasure.getState().frames.get(frameId) ?? new Map(), system?.tokens ?? [])
  const html = `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${CSP}"><style>${fonts}${tokens}${responsive}${mats.css}${BASE_CSS}${opts.still === false ? '' : SETTLED}body>*:first-child{position:relative;box-sizing:border-box;min-height:100%;overflow:hidden;container-type:inline-size}</style></head><body>${mats.defs}${body}</body></html>`
  return { html, w: box.w, h: box.h }
}

/**
 * A frame as it was at a checkpoint, as a PNG object URL (change review, D-166); null when the
 * frame did not exist then, or outside the app.
 */
export async function frameAtCheckpoint(project: string, checkpoint: string, frame: string): Promise<string | null> {
  const at = await commands.checkpointFrameHtml(project, checkpoint, frame)
  if (!at) return null
  const system = useDesign.getState().byProject[project]
  const fonts = await fontFaces(at.html)
  const html = `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${CSP}"><style>${fonts}${system?.css ?? ''}${BASE_CSS}${SETTLED}body>*:first-child{position:relative;box-sizing:border-box;min-height:100%;overflow:hidden;container-type:inline-size}</style></head><body>${at.html}</body></html>`
  const png = await commands.renderHtml(html, at.w, at.h, 1)
  return URL.createObjectURL(new Blob([new Uint8Array(png)], { type: 'image/png' }))
}

/** One layer (a main component) as a static document centred in its tile, for thumbnails. */
export async function layerDocument(pageId: string, id: string): Promise<string> {
  const { project } = useDoc.getState()
  if (!project) throw new Error('no document open')
  const body = await backend.html(project.id, pageId, id, false)
  const tokens = useDesign.getState().byProject[project.id]?.css ?? ''
  const fonts = await fontFaces(body)
  return `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${CSP}"><style>${fonts}${tokens}${BASE_CSS}html,body{height:100%;margin:0;background:transparent}body{display:flex;align-items:center;justify-content:center;overflow:hidden}body>*{zoom:.5;max-width:200%;flex:none;position:relative!important;left:auto!important;top:auto!important}</style></head><body>${body}</body></html>`
}

/** Renders a frame to PNG bytes in the hidden render window. Desktop only. */
export async function renderFrame(frameId: string, scale = 2): Promise<Blob> {
  const { html, w, h } = await frameDocument(frameId)
  const png = await commands.renderHtml(html, w, h, scale)
  return new Blob([new Uint8Array(png)], { type: 'image/png' })
}
