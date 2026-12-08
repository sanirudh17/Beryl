// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Taste boards (D-159): extracting a source's taste, choosing the active one, applying one to
 * frames, and DESIGN.md. Rust measures, drafts and builds boards (`beryl_core::taste`); the editor
 * decodes pictures and samples videos so files never leave the webview. The browser preview keeps
 * tastes in memory and drafts pictures with a small port of the palette (no boards).
 */

import { commands, type Taste_Serialize, type VideoStats_Deserialize } from '../bindings'
import { frameDocument } from '../canvas/render'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'

export type Taste = Taste_Serialize

const preview = new Map<string, Taste[]>()
const listeners = new Set<() => void>()
/** The preview's tastes for a project (the desktop reads them from the design system). */
export const previewTastes = (p: string): Taste[] => preview.get(p) ?? []

function previewSet(p: string, list: Taste[]) {
  preview.set(p, list)
  for (const l of listeners) l()
}
export const onPreviewTastes = (f: () => void) => {
  listeners.add(f)
  return () => listeners.delete(f)
}

/** The taste's slug, as Rust makes it (token names are `<slug>-<role>`). */
export function slug(name: string): string {
  let s = ''
  for (const c of name.toLowerCase()) {
    if (/[a-z0-9]/.test(c)) s += c
    else if (s && !s.endsWith('-')) s += '-'
    if (s.length >= 24) break
  }
  s = s.replace(/-+$/, '')
  return !s || !/^[a-z]/.test(s) ? `t${s}` : s
}

/** About fifteen lines an agent reads before designing in the taste (mirrors Rust). */
export function contextLines(t: Taste): string[] {
  const kind = { image: 'from an image', url: 'from', video: 'from a video', frame: 'from the frame' }[t.source.kind]
  const out = [`Taste "${t.name}" (${kind}${t.source.label ? ` ${t.source.label}` : ''}): design in it.`]
  if (t.feels) out.push(`Feels: ${t.feels}`)
  out.push(`Values (var(--${slug(t.name)}-<role>)): ${t.values.map((v) => `${v.role} ${v.value}`).join(' · ')}`)
  out.push('Rules:', ...t.rules.map((r) => `- ${r}`))
  if (t.swaps.length && !(t.swaps.length === 1 && t.swaps[0] === 'none')) out.push(`Swaps: ${t.swaps.join('; ')}`)
  if (t.avoid) out.push(`Avoid: ${t.avoid}`)
  return out
}

// ---------- decoding in the editor ----------

/** A picture file scaled to at most 220 px a side, as RGBA. */
export async function picturePixels(file: Blob): Promise<{ pixels: Uint8Array; w: number; h: number }> {
  const bmp = await createImageBitmap(file)
  const s = Math.min(1, 220 / Math.max(bmp.width, bmp.height))
  const w = Math.max(1, Math.round(bmp.width * s))
  const h = Math.max(1, Math.round(bmp.height * s))
  const c = new OffscreenCanvas(w, h)
  const x = c.getContext('2d')
  if (!x) throw new Error('this picture could not be drawn')
  x.drawImage(bmp, 0, 0, w, h)
  bmp.close()
  return { pixels: new Uint8Array(x.getImageData(0, 0, w, h).data.buffer), w, h }
}

/**
 * A video sampled at 10 fps (up to 20 s): twelve stills stacked into one picture for the palette,
 * hard cuts where consecutive stills differ sharply, and how much it moves.
 */
export async function videoSample(
  file: Blob,
): Promise<{ pixels: Uint8Array; w: number; h: number; stats: VideoStats_Deserialize }> {
  const url = URL.createObjectURL(file)
  const v = document.createElement('video')
  v.muted = true
  v.preload = 'auto'
  v.src = url
  try {
    await new Promise<void>((ok, fail) => {
      v.onloadeddata = () => ok()
      v.onerror = () => fail(new Error('this video could not be played'))
    })
    const seconds = Number.isFinite(v.duration) ? v.duration : 0
    const span = Math.min(seconds, 20)
    const seek = (t: number) =>
      new Promise<void>((ok) => {
        v.onseeked = () => ok()
        v.currentTime = t
      })
    const SW = 64
    const SH = 36
    const small = new OffscreenCanvas(SW, SH).getContext('2d', { willReadFrequently: true })
    const W = 96
    const H = 54
    const STILLS = 12
    const sheet = new OffscreenCanvas(W, H * STILLS).getContext('2d', { willReadFrequently: true })
    if (!small || !sheet) throw new Error('this video could not be drawn')
    const steps = Math.max(1, Math.floor(span * 10))
    const every = Math.max(1, Math.floor(steps / STILLS))
    let prev: Uint8ClampedArray | null = null
    const diffs: number[] = []
    const cuts: number[] = []
    const stills: string[][] = []
    let still = 0
    for (let i = 0; i < steps; i++) {
      const t = i / 10
      await seek(t)
      small.drawImage(v, 0, 0, SW, SH)
      const px = small.getImageData(0, 0, SW, SH).data
      if (prev) {
        let d = 0
        for (let k = 0; k < px.length; k += 4)
          d +=
            Math.abs((px[k] ?? 0) - (prev[k] ?? 0)) +
            Math.abs((px[k + 1] ?? 0) - (prev[k + 1] ?? 0)) +
            Math.abs((px[k + 2] ?? 0) - (prev[k + 2] ?? 0))
        const level = (d / (SW * SH * 3 * 255)) * 100
        diffs.push(level)
        if (level > 22) cuts.push(Math.round(t * 10) / 10)
      }
      prev = px
      if (i % every === 0 && still < STILLS) {
        sheet.drawImage(v, 0, still * H, W, H)
        const d = sheet.getImageData(0, still * H, W, H).data
        stills.push(topColours(d, 3))
        still++
      }
    }
    const filled = Math.max(1, still)
    const pixels = new Uint8Array(sheet.getImageData(0, 0, W, H * filled).data.buffer)
    const motion = diffs.length
      ? diffs.filter((d) => d <= 22).reduce((a, b) => a + b, 0) / Math.max(1, diffs.filter((d) => d <= 22).length)
      : 0
    return {
      pixels,
      w: W,
      h: H * filled,
      stats: { seconds: Math.round(span * 10) / 10, cuts, motion: Math.round(motion * 10) / 10, stills },
    }
  } finally {
    URL.revokeObjectURL(url)
  }
}

/** The commonest colours of some pixels, quantised to 32 levels a channel. */
function topColours(d: Uint8ClampedArray, n: number): string[] {
  const counts = new Map<number, number>()
  for (let i = 0; i < d.length; i += 4) {
    const k = (((d[i] ?? 0) >> 3) << 10) | (((d[i + 1] ?? 0) >> 3) << 5) | ((d[i + 2] ?? 0) >> 3)
    counts.set(k, (counts.get(k) ?? 0) + 1)
  }
  return [...counts]
    .sort((a, b) => b[1] - a[1])
    .slice(0, n)
    .map(
      ([k]) =>
        `#${[(k >> 10) & 31, (k >> 5) & 31, k & 31].map((c) => ((c << 3) | 4).toString(16).padStart(2, '0')).join('')}`,
    )
}

// ---------- the preview's small draft ----------

function previewDraft(name: string, label: string, pixels: Uint8Array): Taste {
  const counts = new Map<string, number>()
  let total = 0
  for (let i = 0; i < pixels.length; i += 4) {
    if ((pixels[i + 3] ?? 0) < 200) continue
    const q = (v: number) => Math.min(255, Math.round(v / 24) * 24)
    const h = `#${[pixels[i], pixels[i + 1], pixels[i + 2]]
      .map((v) =>
        q(v ?? 0)
          .toString(16)
          .padStart(2, '0'),
      )
      .join('')}`
    counts.set(h, (counts.get(h) ?? 0) + 1)
    total++
  }
  const palette = [...counts].sort((a, b) => b[1] - a[1]).slice(0, 8)
  const lum = (h: string) => {
    const n = Number.parseInt(h.slice(1), 16)
    return 0.2126 * ((n >> 16) & 255) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255)
  }
  const ground = palette[0]?.[0] ?? '#ffffff'
  const ink =
    [...palette].sort((a, b) => Math.abs(lum(b[0]) - lum(ground)) - Math.abs(lum(a[0]) - lum(ground)))[0]?.[0] ??
    '#111111'
  const share = (n: number) => Math.round((n / Math.max(1, total)) * 1000) / 10
  return {
    id: `t${Math.random().toString(36).slice(2, 10)}`,
    name,
    source: { kind: 'image', label },
    feels: lum(ground) < 60 ? 'dark ground; quiet' : 'light ground; quiet',
    values: [
      { role: 'ground', value: ground },
      { role: 'ink', value: ink },
      { role: 'sans', value: '"Inter", system-ui, sans-serif' },
      { role: 'radius', value: '8px' },
    ],
    rules: [
      `Ground ${ground} covers ≈${share(palette[0]?.[1] ?? 0)}% of the surface`,
      `Ink ${ink} for text; ${palette.length} colours in all`,
      'Radius 8px on controls',
    ],
    swaps: [],
    avoid: 'a second accent',
    palette: palette.map(([hex, n]) => ({ hex, share: share(n), lum: Math.round(lum(hex) / 2.55), sat: 0 })),
    typeScale: [],
    fonts: [],
    radii: [],
    shadows: [],
    motion: [],
    notes: ['Drafted by the browser preview: boards are built in the desktop app.'],
    board: null,
    active: false,
    updated: Date.now(),
    by: 'user',
  }
}

// ---------- the API ----------

const nameOf = (file: { name?: string }) => file.name ?? 'picture'

export const tasteApi = {
  async extractPicture(project: string, file: File, name: string | null = null): Promise<Taste> {
    const { pixels, w, h } = await picturePixels(file)
    if (inTauri) return commands.tasteExtractPixels(project, nameOf(file), name, [...pixels], w, h, null)
    const label = nameOf(file)
    const t = previewDraft(name ?? label.replace(/\.[a-z0-9]+$/i, '').replace(/[-_]/g, ' '), label, pixels)
    previewSet(project, [...previewTastes(project), t])
    return t
  },
  async extractVideo(project: string, file: File, name: string | null = null): Promise<Taste> {
    if (!inTauri) throw new Error('Videos are measured in the desktop app.')
    const { pixels, w, h, stats } = await videoSample(file)
    return commands.tasteExtractPixels(project, nameOf(file), name, [...pixels], w, h, stats)
  },
  async extractSite(project: string, url: string, allow: boolean, name: string | null = null): Promise<Taste> {
    if (!inTauri) throw new Error('Websites are measured in the desktop app.')
    return commands.tasteExtractSite(project, url, name, allow)
  },
  async extractFrame(project: string, frame: string, name: string | null = null): Promise<Taste> {
    if (!inTauri) throw new Error('Frames are measured in the desktop app.')
    const n = useDoc.getState().nodes.get(frame)
    const doc = await frameDocument(frame)
    return commands.tasteExtractFrame(project, n?.name ?? 'Frame', doc.html, doc.w, doc.h, name)
  },
  async put(project: string, t: Taste): Promise<Taste> {
    if (inTauri) return commands.tastePut(project, t)
    previewSet(
      project,
      previewTastes(project).map((o) => (o.id === t.id ? t : o)),
    )
    return t
  },
  async remove(project: string, id: string): Promise<void> {
    if (inTauri) {
      await commands.tasteRemove(project, id)
      return
    }
    previewSet(
      project,
      previewTastes(project).filter((t) => t.id !== id),
    )
  },
  async activate(project: string, id: string | null): Promise<void> {
    if (inTauri) {
      await commands.tasteActivate(project, id)
      return
    }
    previewSet(
      project,
      previewTastes(project).map((t) => ({ ...t, active: t.id === id })),
    )
  },
  async apply(project: string, page: string, frames: string[], id: string | null): Promise<void> {
    if (inTauri) {
      await commands.tasteApply(project, page, frames, id)
      return
    }
    const doc = useDoc.getState()
    for (const f of frames) await doc.ops(f, [{ op: 'set_link', ids: [f], link: { taste: id } }])
  },
  async board(project: string, id: string): Promise<string> {
    if (!inTauri) throw new Error('Boards are built in the desktop app.')
    return commands.tasteBoard(project, id)
  },
  async exportDesignMd(project: string, path: string | null = null): Promise<{ path: string; text: string }> {
    if (!inTauri) throw new Error('DESIGN.md is written by the desktop app.')
    return commands.designMdExport(project, path)
  },
}
