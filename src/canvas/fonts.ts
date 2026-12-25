// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The font library designs can use: open-licence faces (OFL-1.1) bundled with the app, so a
 * design looks the same on every machine and nothing is fetched from the web. Frames are
 * sandboxed and cannot load files, so the canvas reads each face once and hands its bytes to the
 * frames that name it (`FontFace` from an ArrayBuffer).
 */

import calSans from '@fontsource/cal-sans/files/cal-sans-latin-400-normal.woff2?url'
import halant400 from '@fontsource/halant/files/halant-latin-400-normal.woff2?url'
import halant600 from '@fontsource/halant/files/halant-latin-600-normal.woff2?url'
import hedvigSans from '@fontsource/hedvig-letters-sans/files/hedvig-letters-sans-latin-400-normal.woff2?url'
import hedvigSerif from '@fontsource/hedvig-letters-serif/files/hedvig-letters-serif-latin-400-normal.woff2?url'
import instrumentSerifItalic from '@fontsource/instrument-serif/files/instrument-serif-latin-400-italic.woff2?url'
import instrumentSerif from '@fontsource/instrument-serif/files/instrument-serif-latin-400-normal.woff2?url'
import bricolage from '@fontsource-variable/bricolage-grotesque/files/bricolage-grotesque-latin-wght-normal.woff2?url'
import dmSans from '@fontsource-variable/dm-sans/files/dm-sans-latin-wght-normal.woff2?url'
import frauncesItalic from '@fontsource-variable/fraunces/files/fraunces-latin-wght-italic.woff2?url'
import fraunces from '@fontsource-variable/fraunces/files/fraunces-latin-wght-normal.woff2?url'
import instrumentSans from '@fontsource-variable/instrument-sans/files/instrument-sans-latin-wght-normal.woff2?url'
import interItalic from '@fontsource-variable/inter/files/inter-latin-wght-italic.woff2?url'
import inter from '@fontsource-variable/inter/files/inter-latin-wght-normal.woff2?url'
import jetbrains from '@fontsource-variable/jetbrains-mono/files/jetbrains-mono-latin-wght-normal.woff2?url'
import manrope from '@fontsource-variable/manrope/files/manrope-latin-wght-normal.woff2?url'
import newsreaderItalic from '@fontsource-variable/newsreader/files/newsreader-latin-wght-italic.woff2?url'
import newsreader from '@fontsource-variable/newsreader/files/newsreader-latin-wght-normal.woff2?url'
import onest from '@fontsource-variable/onest/files/onest-latin-wght-normal.woff2?url'
import jakarta from '@fontsource-variable/plus-jakarta-sans/files/plus-jakarta-sans-latin-wght-normal.woff2?url'
import spaceGrotesk from '@fontsource-variable/space-grotesk/files/space-grotesk-latin-wght-normal.woff2?url'
import { create } from 'zustand'
import { commands } from '../bindings'
import { inTauri } from '../state/settings'
import geist from '../ui/fonts/Geist-Variable.woff2?url'
import geistMono from '../ui/fonts/GeistMono-Variable.woff2?url'

export type FontCategory = 'Project' | 'Library' | 'Sans' | 'Serif' | 'Display' | 'Mono'

export interface Face {
  url: string
  weight: string
  style: 'normal' | 'italic'
}

export interface Font {
  family: string
  category: FontCategory
  faces: Face[]
  /** The CSS stack written into designs: the family, then a sensible fallback. */
  stack: string
}

const v = (url: string, style: Face['style'] = 'normal'): Face => ({ url, weight: '100 900', style })

export const FONTS: Font[] = [
  { family: 'Inter', category: 'Sans', faces: [v(inter), v(interItalic, 'italic')], stack: 'Inter, sans-serif' },
  { family: 'Geist', category: 'Sans', faces: [v(geist)], stack: 'Geist, sans-serif' },
  { family: 'Manrope', category: 'Sans', faces: [v(manrope)], stack: 'Manrope, sans-serif' },
  { family: 'DM Sans', category: 'Sans', faces: [v(dmSans)], stack: '"DM Sans", sans-serif' },
  { family: 'Plus Jakarta Sans', category: 'Sans', faces: [v(jakarta)], stack: '"Plus Jakarta Sans", sans-serif' },
  { family: 'Instrument Sans', category: 'Sans', faces: [v(instrumentSans)], stack: '"Instrument Sans", sans-serif' },
  { family: 'Onest', category: 'Sans', faces: [v(onest)], stack: 'Onest, sans-serif' },
  {
    family: 'Hedvig Letters Sans',
    category: 'Sans',
    faces: [{ url: hedvigSans, weight: '400', style: 'normal' }],
    stack: '"Hedvig Letters Sans", sans-serif',
  },
  {
    family: 'Cal Sans',
    category: 'Display',
    faces: [{ url: calSans, weight: '400', style: 'normal' }],
    stack: '"Cal Sans", sans-serif',
  },
  { family: 'Space Grotesk', category: 'Display', faces: [v(spaceGrotesk)], stack: '"Space Grotesk", sans-serif' },
  {
    family: 'Bricolage Grotesque',
    category: 'Display',
    faces: [v(bricolage)],
    stack: '"Bricolage Grotesque", sans-serif',
  },
  {
    family: 'Fraunces',
    category: 'Serif',
    faces: [v(fraunces), v(frauncesItalic, 'italic')],
    stack: 'Fraunces, serif',
  },
  {
    family: 'Newsreader',
    category: 'Serif',
    faces: [v(newsreader), v(newsreaderItalic, 'italic')],
    stack: 'Newsreader, serif',
  },
  {
    family: 'Instrument Serif',
    category: 'Serif',
    faces: [
      { url: instrumentSerif, weight: '400', style: 'normal' },
      { url: instrumentSerifItalic, weight: '400', style: 'italic' },
    ],
    stack: '"Instrument Serif", serif',
  },
  {
    family: 'Hedvig Letters Serif',
    category: 'Serif',
    faces: [{ url: hedvigSerif, weight: '400', style: 'normal' }],
    stack: '"Hedvig Letters Serif", serif',
  },
  {
    family: 'Halant',
    category: 'Serif',
    faces: [
      { url: halant400, weight: '400', style: 'normal' },
      { url: halant600, weight: '600', style: 'normal' },
    ],
    stack: 'Halant, serif',
  },
  { family: 'Geist Mono', category: 'Mono', faces: [v(geistMono)], stack: '"Geist Mono", monospace' },
  { family: 'JetBrains Mono', category: 'Mono', faces: [v(jetbrains)], stack: '"JetBrains Mono", monospace' },
]

/** Frames fall back to this face when a design names none. */
export const DEFAULT_FONT = 'Inter'

const byName = new Map(FONTS.map((f) => [f.family.toLowerCase(), f]))
const projectByName = new Map<string, Font>()
const libraryByName = new Map<string, Font>()

interface ProjectFontsState {
  projectId: string | null
  fonts: Font[]
  version: number
}

export const useProjectFonts = create<ProjectFontsState>(() => ({
  projectId: null,
  fonts: [],
  version: 0,
}))

/** Families in faces from the backend (project or library fonts), grouped by family. */
function groupFaces(
  list: { family: string; weight: string; style: string; dataUrl: string }[],
  category: FontCategory,
): Font[] {
  const grouped = new Map<string, Font>()
  for (const pf of list) {
    const key = pf.family.toLowerCase()
    const face: Face = {
      url: pf.dataUrl,
      weight: pf.weight || '400',
      style: pf.style === 'italic' ? 'italic' : 'normal',
    }
    const existing = grouped.get(key)
    if (existing) existing.faces.push(face)
    else {
      const quoted = /\s/.test(pf.family) ? `"${pf.family}"` : pf.family
      grouped.set(key, { family: pf.family, category, faces: [face], stack: `${quoted}, sans-serif` })
    }
  }
  return [...grouped.values()]
}

export const useLibraryFonts = create<{ fonts: Font[]; version: number }>(() => ({ fonts: [], version: 0 }))

const familiesCache = new Map<string, string[]>()

/** Loads the app-wide library's fonts (D-200) for the font picker's Library group. */
export async function loadLibraryFonts() {
  if (!inTauri) return
  try {
    const list = groupFaces(await commands.libraryFonts(), 'Library')
    libraryByName.clear()
    familiesCache.clear()
    for (const f of list) libraryByName.set(f.family.toLowerCase(), f)
    useLibraryFonts.setState((s) => ({ fonts: list, version: s.version + 1 }))
  } catch {
    // The picker keeps its other groups.
  }
}

/** The picker's list: project fonts, then the library's, then the bundled ones; one entry per family. */
export function pickerFonts(project: Font[], library: Font[], bundled: Font[]): Font[] {
  const seen = new Set<string>()
  const out: Font[] = []
  for (const f of [...project, ...library, ...bundled]) {
    const key = f.family.toLowerCase()
    if (seen.has(key)) continue
    seen.add(key)
    out.push(f)
  }
  return out
}

/** Loads `<project>/assets/fonts/` for the active project so designs and the font picker use them. */
export async function loadProjectFonts(projectId: string | null) {
  projectByName.clear()
  familiesCache.clear()
  if (!projectId || !inTauri) {
    useProjectFonts.setState((s) => ({ projectId, fonts: [], version: s.version + 1 }))
    return
  }
  try {
    const list = groupFaces(await commands.projectFonts(projectId), 'Project')
    for (const f of list) projectByName.set(f.family.toLowerCase(), f)
    useProjectFonts.setState((s) => ({ projectId, fonts: list, version: s.version + 1 }))
  } catch {
    useProjectFonts.setState((s) => ({ projectId, fonts: [], version: s.version + 1 }))
  }
}

/** Library and project families named in a CSS value (`font-family` or the `font` shorthand). */
export function familiesIn(value: string): string[] {
  const hit = familiesCache.get(value)
  if (hit) return hit
  const out: string[] = []
  for (const part of value.split(',')) {
    // The shorthand puts weight, size and line-height before the first family: keep the words
    // after the last token with a digit in it.
    const words = part.trim().split(/\s+/)
    let last = -1
    words.forEach((w, i) => {
      if (/\d/.test(w) && !/^["']/.test(w)) last = i
    })
    const name = words
      .slice(last + 1)
      .join(' ')
      .replace(/^["']|["']$/g, '')
      .toLowerCase()
    const f = projectByName.get(name) ?? libraryByName.get(name) ?? byName.get(name)
    if (f) out.push(f.family)
  }
  if (familiesCache.size > 512) familiesCache.clear()
  familiesCache.set(value, out)
  return out
}

export const fontByFamily = (family: string) => {
  const key = family.toLowerCase()
  return projectByName.get(key) ?? libraryByName.get(key) ?? byName.get(key)
}

const bytes = new Map<string, Promise<ArrayBuffer>>()

function decodeDataUrl(url: string): ArrayBuffer {
  const comma = url.indexOf(',')
  const b64 = comma >= 0 ? url.slice(comma + 1) : ''
  const bin = atob(b64)
  const arr = new Uint8Array(bin.length)
  for (let i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i)
  return arr.buffer
}

/** A face's bytes, read once per session. */
export function faceBytes(url: string): Promise<ArrayBuffer> {
  let p = bytes.get(url)
  if (!p) {
    p = url.startsWith('data:') ? Promise.resolve(decodeDataUrl(url)) : fetch(url).then((r) => r.arrayBuffer())
    bytes.set(url, p)
  }
  return p
}

const loadedHere = new Set<string>()

/** Loads a family into the editor itself (the font picker previews each face in its own type). */
export async function loadInEditor(family: string) {
  const f = fontByFamily(family)
  if (!f || loadedHere.has(f.family)) return
  loadedHere.add(f.family)
  for (const face of f.faces) {
    const ff = new FontFace(f.family, await faceBytes(face.url), { weight: face.weight, style: face.style })
    document.fonts.add(await ff.load())
  }
}
