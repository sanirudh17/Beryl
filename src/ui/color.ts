// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Colour maths for Beryl's chrome: sRGB ↔ OKLCH, WCAG contrast, accent generation and
 * chrome tone. Pure functions, no DOM; tested in color.test.ts.
 */

export type Rgb = readonly [number, number, number] // 0..1, gamma-encoded sRGB
export type Oklch = { l: number; c: number; h: number }

const clamp01 = (v: number) => Math.min(1, Math.max(0, v))
const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
const toGamma = (c: number) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055)

export function parseHex(hex: string): Rgb {
  const h = hex.replace('#', '')
  const full =
    h.length === 3
      ? h
          .split('')
          .map((c) => c + c)
          .join('')
      : h
  if (!/^[0-9a-fA-F]{6}$/.test(full)) throw new Error(`not a hex colour: ${hex}`)
  return [0, 2, 4].map((i) => Number.parseInt(full.slice(i, i + 2), 16) / 255) as unknown as Rgb
}

export function toHex(rgb: Rgb): string {
  return `#${rgb
    .map((v) =>
      Math.round(clamp01(v) * 255)
        .toString(16)
        .padStart(2, '0'),
    )
    .join('')}`
}

function rgbToOklab([r, g, b]: Rgb): [number, number, number] {
  const lr = toLinear(r)
  const lg = toLinear(g)
  const lb = toLinear(b)
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb)
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb)
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb)
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ]
}

function oklabToLinear([L, a, b]: [number, number, number]): [number, number, number] {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960771 * l - 0.7034186147 * m + 1.707614701 * s,
  ]
}

export function hexToOklch(hex: string): Oklch {
  const [l, a, b] = rgbToOklab(parseHex(hex))
  const c = Math.hypot(a, b)
  const h = c < 1e-6 ? 0 : ((Math.atan2(b, a) * 180) / Math.PI + 360) % 360
  return { l, c, h }
}

function inGamut(lin: [number, number, number]) {
  return lin.every((v) => v >= -1e-4 && v <= 1 + 1e-4)
}

/** OKLCH → hex, reducing chroma (never hue or lightness) until the colour fits sRGB. */
export function oklchToHex({ l, c, h }: Oklch): string {
  const rad = (h * Math.PI) / 180
  let chroma = c
  for (let i = 0; i < 40; i++) {
    const lin = oklabToLinear([l, chroma * Math.cos(rad), chroma * Math.sin(rad)])
    if (inGamut(lin) || chroma < 1e-4) {
      return toHex(lin.map((v) => toGamma(clamp01(v))) as unknown as Rgb)
    }
    chroma *= 0.92
  }
  return toHex(oklabToLinear([l, 0, 0]).map((v) => toGamma(clamp01(v))) as unknown as Rgb)
}

export function luminance(hex: string): number {
  const [r, g, b] = parseHex(hex).map(toLinear) as [number, number, number]
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

export function contrast(a: string, b: string): number {
  const x = luminance(a)
  const y = luminance(b)
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}

/** Text colour for small labels on a coloured fill (people's and agents' pills): white or
 * near-black, whichever contrasts more. The collaborator and agent palettes are chosen so the
 * winner always reaches WCAG AA 4.5:1. */
export function inkOn(fill: string): string {
  return contrast(fill, '#ffffff') >= contrast(fill, '#111113') ? '#ffffff' : '#111113'
}

export type Theme = 'light' | 'dark'

export interface AccentPair {
  accent: string
  hover: string
  subtle: string
  onAccent: string
}

/** "6% darker in OKLCH" (light) or "6% lighter" (dark): a relative change in OKLCH lightness. */
export function accentHover(hex: string, theme: Theme): string {
  const o = hexToOklch(hex)
  return oklchToHex({ ...o, l: theme === 'light' ? o.l * 0.94 : Math.min(1, o.l * 1.06) })
}

export function withAlpha(hex: string, alpha: number): string {
  const [r, g, b] = parseHex(hex).map((v) => Math.round(v * 255))
  return `rgb(${r} ${g} ${b} / ${alpha})`
}

export function accentPair(hex: string, theme: Theme, onAccent: string): AccentPair {
  return {
    accent: hex,
    hover: accentHover(hex, theme),
    subtle: withAlpha(hex, theme === 'light' ? 0.1 : 0.16),
    onAccent,
  }
}

export interface CustomAccentResult {
  light: string
  dark: string
  /** False when no lightness for this hue reaches 4.5:1 on the surface and 3:1 on the canvas. */
  reachable: boolean
}

const SURF = { light: '#ffffff', dark: '#151515' }
const CANVAS = { light: '#f0f1f3', dark: '#0e0e0e' }

/**
 * A custom accent from an OKLCH hue: starts from a vivid mid-lightness colour and moves its
 * lightness (darker in light, lighter in dark) until it reaches 4.5:1 against the surface and
 * 3:1 against the canvas. Reports when a hue cannot get there.
 */
export function customAccent(hue: number, surfaces = SURF, canvases = CANVAS): CustomAccentResult {
  const solve = (theme: Theme) => {
    const start = theme === 'light' ? 0.62 : 0.72
    const step = theme === 'light' ? -0.005 : 0.005
    for (let l = start; l > 0.2 && l < 0.97; l += step) {
      const hex = oklchToHex({ l, c: 0.16, h: hue })
      if (contrast(hex, surfaces[theme]) >= 4.5 && contrast(hex, canvases[theme]) >= 3) return hex
    }
    return null
  }
  const light = solve('light')
  const dark = solve('dark')
  return {
    light: light ?? oklchToHex({ l: 0.45, c: 0.16, h: hue }),
    dark: dark ?? oklchToHex({ l: 0.78, c: 0.16, h: hue }),
    reachable: light !== null && dark !== null,
  }
}

export type ToneName = 'neutral' | 'cool' | 'warm'

/** Chroma added to every chrome grey for a tone, and the hue it leans toward (DECISIONS D-056). */
export const TONE = {
  neutral: null,
  cool: { hue: 255, chroma: 0.012 },
  warm: { hue: 75, chroma: 0.012 },
} as const

/** Shifts a neutral chrome grey toward the tone's hue, keeping its lightness. */
export function toneGrey(hex: string, tone: ToneName): string {
  const t = TONE[tone]
  if (!t) return hex
  const o = hexToOklch(hex)
  // Near-white and near-black greys take less chroma so they never look coloured.
  const edge = Math.min(o.l, 1 - o.l) / 0.15
  return oklchToHex({ l: o.l, c: t.chroma * Math.min(1, edge + 0.35), h: t.hue })
}

// ---------- the OKLCH picker (D-156) ----------

export type Oklcha = Oklch & { a: number }

/** True when an OKLCH colour sits inside sRGB (the picker shades the rest). */
export function oklchInGamut({ l, c, h }: Oklch): boolean {
  const rad = (h * Math.PI) / 180
  return inGamut(oklabToLinear([l, c * Math.cos(rad), c * Math.sin(rad)]))
}

const num = (s: string | undefined, pct = 1) => {
  if (s === undefined) return Number.NaN
  const t = s.trim()
  return t.endsWith('%') ? (Number.parseFloat(t) / 100) * pct : Number.parseFloat(t)
}

/** Reads `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()/rgba()` and `oklch()` into OKLCH + alpha. */
export function parseColor(css: string): Oklcha | null {
  const v = css.trim().toLowerCase()
  let m = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.exec(v)
  if (m) {
    let h = m[1] as string
    if (h.length <= 4) h = [...h].map((c) => c + c).join('')
    const a = h.length === 8 ? Number.parseInt(h.slice(6), 16) / 255 : 1
    return { ...hexToOklch(`#${h.slice(0, 6)}`), a }
  }
  m = /^oklch\(\s*([\d.]+%?)\s+([\d.]+%?)\s+([\d.]+)(?:deg)?\s*(?:\/\s*([\d.]+%?))?\s*\)$/.exec(v)
  if (m) {
    const lightness = num(m[1])
    const c = (m[2] as string).endsWith('%') ? num(m[2], 0.4) : num(m[2])
    const out = { l: lightness, c, h: num(m[3]) % 360, a: m[4] ? num(m[4]) : 1 }
    return [out.l, out.c, out.h, out.a].every(Number.isFinite) ? out : null
  }
  m = /^rgba?\(\s*([\d.]+%?)[\s,]+([\d.]+%?)[\s,]+([\d.]+%?)\s*(?:[,/]\s*([\d.]+%?))?\s*\)$/.exec(v)
  if (m) {
    const ch = [m[1], m[2], m[3]].map((x) => ((x as string).endsWith('%') ? num(x) : num(x) / 255))
    if (!ch.every(Number.isFinite)) return null
    return { ...hexToOklch(toHex(ch as unknown as Rgb)), a: m[4] ? num(m[4]) : 1 }
  }
  return null
}

const round = (v: number, d: number) => Number(v.toFixed(d))

/** `oklch(L C H)` with an alpha only when it is not 1. */
export function formatOklch({ l, c, h, a }: Oklcha): string {
  const body = `${round(l, 3)} ${round(c, 3)} ${round(c < 1e-4 ? 0 : h, 1)}`
  return a < 1 ? `oklch(${body} / ${round(a, 2)})` : `oklch(${body})`
}

/** `#rrggbb`, or `#rrggbbaa` when translucent; out-of-gamut colours lose chroma first. */
export function formatHex({ l, c, h, a }: Oklcha): string {
  const hex = oklchToHex({ l, c, h })
  if (a >= 1) return hex
  return `${hex}${Math.round(Math.min(1, Math.max(0, a)) * 255)
    .toString(16)
    .padStart(2, '0')}`
}
