// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Materials (D-165): what a layer's `mat` settings draw as. Frosted, Tinted and Grain are CSS;
 * Liquid glass is an SVG filter per layer (displacement from the layer's shape, frost, chromatic
 * dispersion, saturation) used as its backdrop filter, with a rim, glow and shadow; Shader layers
 * are drawn by Beryl's WebGL2 renderer. Presets are Material tokens (`kind:glass;blur:6;…`); a
 * layer names one and overrides what it wants. Rust's `material.rs` checks the same settings and
 * draws the fallback agents see in screenshots.
 */

import type { NodeData } from '../doc/types'
import { renderShader, shaderFallback } from './shaders'
import type { Token } from './system'

export type Mat = Record<string, string>

export const MATERIAL_KINDS = [
  { value: 'none', label: 'None' },
  { value: 'frosted', label: 'Frosted' },
  { value: 'glass', label: 'Liquid glass' },
  { value: 'tinted', label: 'Tinted' },
  { value: 'grain', label: 'Grain' },
  { value: 'shader', label: 'Shader' },
] as const

/** Built-in presets (the same values as Rust's `material::PRESETS`). */
export const MATERIAL_PRESETS: { name: string; label: string; value: string }[] = [
  {
    name: 'clear',
    label: 'Clear',
    value:
      'kind:glass;blur:1;saturate:140;tint:#ffffff;tint-amount:4;thickness:28;bezel:22;refraction:70;rim:60;rim-angle:135;dispersion:20;glow:10;shadow:20',
  },
  {
    name: 'regular',
    label: 'Regular',
    value:
      'kind:glass;blur:6;saturate:160;tint:#ffffff;tint-amount:14;thickness:22;bezel:18;refraction:50;rim:50;rim-angle:135;dispersion:10;glow:15;shadow:25',
  },
  {
    name: 'frosted',
    label: 'Frosted',
    value: 'kind:frosted;blur:24;saturate:150;tint:#ffffff;tint-amount:30;rim:30;shadow:20',
  },
  {
    name: 'tinted',
    label: 'Tinted',
    value: 'kind:tinted;blur:16;saturate:160;tint:#3b6cff;tint-amount:35;rim:30;shadow:20',
  },
  {
    name: 'dark',
    label: 'Dark',
    value:
      'kind:glass;blur:10;saturate:120;tint:#101014;tint-amount:45;thickness:18;bezel:16;refraction:40;rim:25;rim-angle:135;dispersion:8;glow:0;shadow:35',
  },
  {
    name: 'solid',
    label: 'Solid',
    value: 'kind:frosted;blur:26;saturate:180;tint:#f7f8fb;tint-amount:60;rim:45;shadow:28',
  },
  {
    name: 'solid-dark',
    label: 'Solid dark',
    value: 'kind:frosted;blur:26;saturate:100;tint:#303030;tint-amount:46;rim:16;shadow:60',
  },
]

/** Defaults when a kind is first chosen. */
export const KIND_DEFAULTS: Record<string, string> = {
  frosted: 'frosted',
  glass: 'regular',
  tinted: 'tinted',
  grain: '',
  shader: '',
}

export function parsePreset(v: string): Mat {
  const out: Mat = {}
  for (const d of v.split(';')) {
    const i = d.indexOf(':')
    if (i > 0) out[d.slice(0, i).trim()] = d.slice(i + 1).trim()
  }
  return out
}

export const presetValue = (m: Mat) =>
  Object.entries(m)
    .filter(([k]) => k !== 'preset')
    .map(([k, v]) => `${k}:${v}`)
    .join(';')

/** A layer's settings over its preset (a project Material token, else a built-in). */
export function resolveMaterial(mat: [string, string][] | undefined, tokens: Token[]): Mat {
  const own = Object.fromEntries(mat ?? [])
  let base: Mat = {}
  if (own.preset) {
    const t = tokens.find((x) => x.name === own.preset && x.kind === 'material')
    const v = t?.light ?? MATERIAL_PRESETS.find((p) => p.name === own.preset)?.value
    if (v) base = parsePreset(v)
  }
  return { ...base, ...own }
}

const num = (m: Mat, k: string, d: number) => {
  const v = Number.parseFloat(m[k] ?? '')
  return Number.isFinite(v) ? v : d
}

/** The first corner radius in a style, in px (glass maps follow the layer's shape). */
export function radiusOf(style: [string, string][]): number {
  const v = style.find(([k]) => k === 'border-radius')?.[1] ?? ''
  const n = Number.parseFloat(v)
  return Number.isFinite(n) ? n : 0
}

export function grainUrl(amount: number): string {
  const a = (Math.max(0, Math.min(1, amount)) * 0.9).toFixed(2)
  return `url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='160' height='160'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.85' numOctaves='3' stitchTiles='stitch'/><feColorMatrix values='0 0 0 0 .5 0 0 0 0 .5 0 0 0 0 .5 0 0 0 ${a} 0'/></filter><rect width='160' height='160' filter='url(%23n)'/></svg>")`
}

// ---------- glass maps (Worker) ----------

const maps = new Map<string, Promise<string>>()
let worker: Worker | null = null
const waiting = new Map<string, (url: string) => void>()

/** The displacement map for a size and shape, made once in a Worker and cached. */
export function glassMap(w: number, h: number, r: number, bezel: number): Promise<string> {
  const key = `${Math.round(w)}x${Math.round(h)}r${Math.round(r)}b${Math.round(bezel)}`
  const have = maps.get(key)
  if (have) return have
  if (!worker) {
    worker = new Worker(new URL('./glass.worker.ts', import.meta.url), { type: 'module' })
    worker.onmessage = (e: MessageEvent<{ key: string; url: string }>) => {
      waiting.get(e.data.key)?.(e.data.url)
      waiting.delete(e.data.key)
    }
  }
  const p = new Promise<string>((done) => waiting.set(key, done))
  maps.set(key, p)
  worker.postMessage({ key, w, h, r, bezel })
  if (maps.size > 400) maps.delete(maps.keys().next().value as string)
  return p
}

// ---------- CSS and filters ----------

function shadows(m: Mat, kind: string): string[] {
  const out: string[] = []
  const rim = num(m, 'rim', 0) / 100
  if (rim > 0 && kind !== 'grain' && kind !== 'shader') {
    const a = (num(m, 'rim-angle', 135) * Math.PI) / 180
    out.push(
      `inset ${(-Math.cos(a)).toFixed(1)}px ${Math.sin(a).toFixed(1)}px 0 rgb(255 255 255 / ${(rim * 0.9).toFixed(2)})`,
    )
    out.push(`inset 0 0 0 1px rgb(255 255 255 / ${(rim * 0.35).toFixed(2)})`)
  }
  const glow = num(m, 'glow', 0) / 100
  if (glow > 0) out.push(`inset 0 0 24px rgb(255 255 255 / ${(glow * 0.5).toFixed(2)})`)
  const sh = num(m, 'shadow', 0) / 100
  if (sh > 0)
    out.push(
      `0 ${(4 + 12 * sh).toFixed(0)}px ${(12 + 36 * sh).toFixed(0)}px rgb(0 0 0 / ${(0.08 + 0.22 * sh).toFixed(2)})`,
    )
  // The legibility layer (D-165): the frame sets --b-scrim from what is behind the text.
  if (m.contrast === 'on') out.push('inset 0 0 0 100vmax var(--b-scrim, transparent)')
  return out
}

/** The SVG filter that makes a layer liquid glass. */
function glassFilter(fid: string, m: Mat, w: number, h: number, map: string): string {
  const scale = num(m, 'thickness', 22) * (num(m, 'refraction', 50) / 100) * 2
  const blur = num(m, 'blur', 6) / 2
  const disp = num(m, 'dispersion', 0) / 100
  const sat = num(m, 'saturate', 150) / 100
  const dm = (s: number, out: string) =>
    `<feDisplacementMap in="blur" in2="map" scale="${s.toFixed(1)}" xChannelSelector="R" yChannelSelector="G" result="${out}"/>`
  // Keeps one colour channel of a displaced copy, for the dispersion fringe.
  const only = (c: number, out: string, src: string) => {
    const rows = [0, 1, 2].map((i) => [0, 1, 2, 3, 4].map((j) => (i === c && j === c ? 1 : 0)).join(' '))
    return `<feColorMatrix in="${src}" type="matrix" values="${rows.join(' ')} 0 0 0 1 0" result="${out}"/>`
  }
  const body =
    disp > 0
      ? `${dm(scale, 'dr')}${dm(scale * (1 - disp * 0.5), 'dg')}${dm(scale * (1 - disp), 'db')}${only(0, 'r', 'dr')}${only(1, 'g', 'dg')}${only(2, 'b', 'db')}<feBlend in="r" in2="g" mode="screen" result="rg"/><feBlend in="rg" in2="b" mode="screen" result="disp"/>`
      : dm(scale, 'disp')
  return `<filter id="${fid}" x="0" y="0" width="${w}" height="${h}" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB"><feGaussianBlur in="SourceGraphic" stdDeviation="${blur.toFixed(1)}" result="blur"/><feImage href="${map}" x="0" y="0" width="${w}" height="${h}" preserveAspectRatio="none" result="map"/>${body}<feColorMatrix in="disp" type="saturate" values="${sat.toFixed(2)}"/></filter>`
}

export interface MaterialsPayload {
  css: string
  /** SVG filter definitions, injected into the frame (D-031: they must live in its document). */
  defs: string
  /** Layers that keep their text readable (the frame measures what is behind them). */
  contrast: string[]
  /** Whether any shader layer moves (the frame re-renders it while playing). */
  animated: boolean
}

/**
 * Everything a set of nodes needs to draw their materials. `sizes` are the layers' measured
 * boxes (glass maps and shader images are made at their size); `t` is the shader clock.
 */
export async function materialsFor(
  nodes: NodeData[],
  sizes: Map<string, { w: number; h: number }>,
  tokens: Token[],
  t = 0,
): Promise<MaterialsPayload> {
  const rules: string[] = []
  const defs: string[] = []
  const contrast: string[] = []
  let animated = false
  for (const n of nodes) {
    if (!n.mat?.length) continue
    const m = resolveMaterial(n.mat, tokens)
    const kind = m.kind ?? ''
    if (!kind || kind === 'none') continue
    const size = sizes.get(n.id)
    const d: string[] = []
    const tint = m.tint ?? '#ffffff'
    const amount = num(m, 'tint-amount', kind === 'tinted' ? 35 : 20)
    if (kind === 'frosted' || kind === 'tinted' || (kind === 'glass' && !size)) {
      const blur = kind === 'glass' ? Math.max(8, num(m, 'blur', 6)) : num(m, 'blur', 20)
      d.push(`backdrop-filter: blur(${blur}px) saturate(${num(m, 'saturate', 150)}%)`)
      d.push(`background-color: color-mix(in oklab, ${tint} ${amount}%, transparent)`)
    } else if (kind === 'glass' && size) {
      const w = Math.max(1, Math.round(size.w))
      const h = Math.max(1, Math.round(size.h))
      const map = await glassMap(w, h, radiusOf(n.style), num(m, 'bezel', 18))
      const fid = `b-glass-${n.id}`
      defs.push(glassFilter(fid, m, w, h, map))
      d.push(`backdrop-filter: url(#${fid})`)
      d.push(`background-color: color-mix(in oklab, ${tint} ${amount}%, transparent)`)
    } else if (kind === 'shader') {
      const colors = (m.colors ?? '#7c5cff, #00c2ff, #ff7ab6, #ffd166')
        .split(',')
        .map((c) => c.trim())
        .filter(Boolean)
      const speed = num(m, 'speed', 30)
      if (speed > 0) animated = true
      const img =
        size && renderShader(m.shader ?? 'mesh', colors, size.w, size.h, (t * speed) / 30 + num(m, 'seed', 0), m.glsl)
      d.push(`background-image: ${img ? `url("${img}")` : shaderFallback(colors)}`)
      d.push('background-size: 100% 100%')
    }
    const sh = shadows(m, kind)
    if (sh.length) d.push(`box-shadow: ${sh.join(', ')}`)
    if (kind === 'grain' || num(m, 'grain', 0) > 0) {
      const g = num(m, 'grain', 30) / 100
      // The grain tile goes over the layer's own background, not instead of it.
      const own = n.style.find(([k]) => k === 'background-image' || k === 'background')?.[1]
      const over = kind === 'shader' ? '' : own && !/url\(/.test(own) && /gradient/.test(own) ? `, ${own}` : ''
      if (kind !== 'shader') d.push(`background-image: ${grainUrl(g)}${over}`)
      d.push('background-blend-mode: overlay')
    }
    if (m.contrast === 'on') contrast.push(n.id)
    rules.push(`[data-b-id="${n.id}"]{${d.map((x) => `${x} !important`).join(';')}}`)
  }
  return {
    css: rules.join(''),
    defs: defs.length
      ? `<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0" style="position:absolute;width:0;height:0" aria-hidden="true"><defs>${defs.join('')}</defs></svg>`
      : '',
    contrast,
    animated,
  }
}

export interface PlayingShader {
  id: string
  kind: string
  colors: string[]
  w: number
  h: number
  /** The shader clock at `t` seconds of play. */
  at: (t: number) => number
  glsl?: string
}

/** The moving shader layers among `nodes` at their measured sizes: what a playing frame redraws. */
export function playingShaders(
  nodes: NodeData[],
  sizes: Map<string, { w: number; h: number }>,
  tokens: Token[],
): PlayingShader[] {
  const out: PlayingShader[] = []
  for (const n of nodes) {
    if (!n.mat?.length || n.hidden) continue
    const m = resolveMaterial(n.mat, tokens)
    if (m.kind !== 'shader') continue
    const speed = num(m, 'speed', 30)
    const size = sizes.get(n.id)
    if (!(speed > 0) || !size || size.w < 1 || size.h < 1) continue
    const seed = num(m, 'seed', 0)
    out.push({
      id: n.id,
      kind: m.shader ?? 'mesh',
      colors: (m.colors ?? '#7c5cff, #00c2ff, #ff7ab6, #ffd166')
        .split(',')
        .map((c) => c.trim())
        .filter(Boolean),
      w: size.w,
      h: size.h,
      at: (t) => (t * speed) / 30 + seed,
      glsl: m.glsl,
    })
  }
  return out
}
