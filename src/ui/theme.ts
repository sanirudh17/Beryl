// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Turns settings + the OS environment into the chrome's CSS variables and root attributes.
 * Accent, tone and canvas background change Beryl's chrome only, never a design's frames.
 */

import type { AccentPreset, AppearanceEnv_Serialize, GlassBlocker, Settings_Serialize } from '../bindings'
import { accentPair, contrast, customAccent, type Theme, type ToneName, toneGrey } from './color'

export type Settings = Settings_Serialize
export type AppearanceEnv = AppearanceEnv_Serialize

export const ACCENT_PRESETS: Record<Exclude<AccentPreset, 'custom' | 'graphite'>, { light: string; dark: string }> = {
  cobalt: { light: '#2068cb', dark: '#58a2f2' },
  beryl: { light: '#007b8f', dark: '#48beca' },
  iris: { light: '#6356bf', dark: '#9d98f2' },
  jade: { light: '#007c59', dark: '#54c398' },
}

export const ACCENT_LABELS: Record<AccentPreset, string> = {
  cobalt: 'Cobalt',
  beryl: 'Beryl',
  iris: 'Iris',
  jade: 'Jade',
  graphite: 'Graphite',
  custom: 'Custom',
}

/** The solid chrome greys per theme (BUILD §12 with D-055's AA fixes). Alpha borders in dark are not toned. */
export const GREYS: Record<Theme, Record<string, string>> = {
  light: {
    '--bg-window': '#f5f6f7',
    '--canvas': '#f0f1f3',
    '--surface': '#ffffff',
    '--surface-2': '#f6f7f8',
    '--surface-3': '#edeff1',
    '--border': '#e1e4e8',
    '--hairline': '#eceef1',
    '--text': '#111315',
    '--text-2': '#5b6168',
    '--text-3': '#676d74',
  },
  dark: {
    '--bg-window': '#0a0a0a',
    '--canvas': '#0e0e0e',
    '--surface': '#151515',
    '--surface-2': '#1b1b1b',
    '--surface-3': '#232323',
    '--text': '#ededed',
    '--text-2': '#a3a3a3',
    '--text-3': '#8c8c8c',
  },
}

/** Every variable applyAppearance may set, across both themes. */
const MANAGED = new Set([
  ...Object.keys(GREYS.light),
  ...Object.keys(GREYS.dark),
  '--accent',
  '--accent-hover',
  '--accent-subtle',
  '--on-accent',
  '--selection',
  '--primary',
  '--canvas-page',
  '--dot',
])

const ON_ACCENT: Record<Theme, string> = { light: '#ffffff', dark: '#0a0a0a' }
const COBALT = ACCENT_PRESETS.cobalt

export function resolveTheme(settings: Settings, env: AppearanceEnv | null): Theme {
  if (settings.theme === 'light') return 'light'
  if (settings.theme === 'dark') return 'dark'
  if (env) return env.systemDark ? 'dark' : 'light'
  return typeof matchMedia === 'function' && matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
}

export function effectiveMaterial(settings: Settings, env: AppearanceEnv | null): 'solid' | 'glass' {
  return settings.material === 'glass' && env !== null && !env.glassBlocker ? 'glass' : 'solid'
}

export const GLASS_BLOCKER_NOTE: Record<GlassBlocker, string> = {
  windows10: 'Glass needs Windows 11, so Beryl uses Solid here.',
  transparencyOff: 'Windows transparency effects are off, so Beryl uses Solid.',
  batterySaver: 'Battery saver is on, so Beryl uses Solid until it turns off.',
  highContrast: 'High contrast is on, so Beryl uses Solid.',
  unsupported: 'Glass is not available on this system, so Beryl uses Solid.',
}

export interface ResolvedAccent {
  accent: string
  /** Canvas selection and focus colour: Cobalt when the chrome accent is Graphite. */
  selection: string
  reachable: boolean
}

export function resolveAccent(settings: Settings, theme: Theme, greys: Record<string, string>): ResolvedAccent {
  const { preset, customHue } = settings.accent
  if (preset === 'graphite') {
    return { accent: greys['--text'] ?? GREYS[theme]['--text'] ?? '#111315', selection: COBALT[theme], reachable: true }
  }
  if (preset === 'custom') {
    const r = customAccent(customHue ?? 255)
    return { accent: r[theme], selection: r[theme], reachable: r.reachable }
  }
  const hex = ACCENT_PRESETS[preset][theme]
  return { accent: hex, selection: hex, reachable: true }
}

/** Every CSS variable the runtime overrides for these settings. */
export function chromeVars(settings: Settings, theme: Theme): Record<string, string> {
  const tone = settings.tone as ToneName
  const greys: Record<string, string> = {}
  for (const [name, hex] of Object.entries(GREYS[theme])) greys[name] = toneGrey(hex, tone)

  const { accent, selection } = resolveAccent(settings, theme, greys)
  const pair = accentPair(accent, theme, ON_ACCENT[theme])
  const vars: Record<string, string> = {
    ...greys,
    '--accent': pair.accent,
    '--accent-hover': pair.hover,
    '--accent-subtle': pair.subtle,
    '--on-accent': contrast(pair.accent, '#ffffff') >= contrast(pair.accent, '#0a0a0a') ? '#ffffff' : '#0a0a0a',
    '--selection': selection,
    '--primary': greys['--text'] ?? '',
    '--canvas-page': canvasBackground(settings, theme, greys['--canvas'] ?? ''),
  }
  return vars
}

const CANVAS_BG: Record<string, string> = {
  lightGrey: '#e6e7e9',
  white: '#ffffff',
  dark: '#1c1c1c',
  black: '#000000',
}

/** The default canvas background for new pages (Settings → Appearance), resolved to a colour. */
export function canvasBackground(settings: Settings, _theme: Theme, themeCanvas: string): string {
  const { preset, custom } = settings.canvasBg
  if (preset === 'default') return themeCanvas
  if (preset === 'custom') return /^#[0-9a-f]{6}$/i.test(custom) ? custom : themeCanvas
  return CANVAS_BG[preset] ?? themeCanvas
}

/** Dot-grid ink that stays visible on any canvas colour (light dots on dark grounds, and back). */
export function dotColour(canvasHex: string): string {
  return contrast(canvasHex, '#000000') > contrast(canvasHex, '#ffffff')
    ? 'rgb(17 19 21 / 0.16)'
    : 'rgb(237 237 237 / 0.38)'
}

/**
 * Glass text strengthens as the glass clears (user request, 2026-12-07): at transparency t,
 * primary text moves toward pure black or white, and secondary and tertiary text toward
 * primary, so text stays readable over whatever the desktop shows. Frosted (t = 0) is unchanged.
 */
export function glassInk(vars: Record<string, string>, theme: Theme, t: number): Record<string, string> {
  const k = Math.min(1, Math.max(0, t))
  const pure = theme === 'dark' ? '#fff' : '#0a0c0e'
  const text = vars['--text'] ?? GREYS[theme]['--text'] ?? pure
  const mix = (to: string, amount: number, from: string) =>
    `color-mix(in oklab, ${to} ${Math.round(amount * 100)}%, ${from})`
  if (theme === 'light') {
    // Light glass sits over blurred desktop colours that can be dark; keep all three text ranks
    // decisively dark charcoal/ink so muted labels, icons and paths stay clearly readable.
    const strong = mix(pure, 0.55 + k * 0.45, text)
    return {
      '--text': strong,
      '--text-2': mix(strong, 0.52 + k * 0.34, vars['--text-2'] ?? GREYS.light['--text-2'] ?? text),
      '--text-3': mix(strong, 0.44 + k * 0.34, vars['--text-3'] ?? GREYS.light['--text-3'] ?? text),
    }
  }
  const strong = mix(pure, k, text)
  return {
    '--text': strong,
    '--text-2': mix(strong, k * 0.8, vars['--text-2'] ?? GREYS[theme]['--text-2'] ?? text),
    '--text-3': mix(strong, k * 0.7, vars['--text-3'] ?? GREYS[theme]['--text-3'] ?? text),
  }
}

export function applyAppearance(root: HTMLElement, settings: Settings, env: AppearanceEnv | null): void {
  const theme = resolveTheme(settings, env)
  root.dataset.theme = theme
  root.dataset.material = effectiveMaterial(settings, env)
  // A chosen canvas colour (Settings or the page's Fill) wins over the glass canvas tone.
  if (settings.canvasBg.preset === 'default') delete root.dataset.canvasBg
  else root.dataset.canvasBg = settings.canvasBg.preset
  root.dataset.tone = settings.tone
  const vars = chromeVars(settings, theme)
  vars['--dot'] = dotColour(vars['--canvas-page'] ?? '#f0f1f3')
  // In Glass the window base must stay see-through so Acrylic shows; glass.css owns it then.
  if (root.dataset.material === 'glass') {
    delete vars['--bg-window']
    if (theme === 'light') {
      // Let glass.css supply darker alpha borders and hairlines over light acrylic.
      delete vars['--border']
      delete vars['--hairline']
    }
    Object.assign(vars, glassInk(vars, theme, (settings.glassTransparency ?? 50) / 100))
  }
  // Clear what the other theme set, so tokens.css supplies anything this theme leaves alone
  // (dark borders are alpha values that tone never touches).
  for (const k of MANAGED) if (!(k in vars)) root.style.removeProperty(k)
  for (const [k, v] of Object.entries(vars)) root.style.setProperty(k, v)
  root.style.setProperty('--glass-t', String(Math.min(100, Math.max(0, settings.glassTransparency ?? 50)) / 100))
}
