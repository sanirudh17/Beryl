// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import {
  contrast,
  customAccent,
  formatHex,
  formatOklch,
  hexToOklch,
  inkOn,
  type Oklcha,
  oklchInGamut,
  oklchToHex,
  parseColor,
  toneGrey,
} from './color'
import type { Settings } from './theme'
import { ACCENT_PRESETS, chromeVars, GREYS } from './theme'

describe('inkOn', () => {
  it('keeps every collaborator and agent label at AA contrast (D-155)', () => {
    const fills = ['#0ca678', '#e8590c', '#ae3ec9', '#d6336c', '#1098ad', '#e67700', '#237a36', '#5c7cfa', '#2068cb']
    for (const f of fills) expect(contrast(f, inkOn(f))).toBeGreaterThanOrEqual(4.5)
    expect(inkOn('#e67700')).toBe('#111113')
    expect(inkOn('#1d1d1f')).toBe('#ffffff')
  })
})

const base: Settings = {
  theme: 'system',
  material: 'solid',
  accent: { preset: 'cobalt', customHue: 255 },
  tone: 'neutral',
  canvasBg: { preset: 'default', custom: '#F0F1F3' },
  glassTransparency: 50,
  projectDir: null,
  onlineAssets: true,
  measureSites: false,
  agentLimit: 4,
  onboarded: true,
  scrollZooms: true,
  libraryWithoutAsking: false,
  agentDrafts: false,
  coreSkills: [],
  autoBackup: 'never',
  panels: {
    leftWidth: 248,
    rightWidth: 264,
    leftOpen: true,
    rightOpen: true,
    minimap: true,
    dock: {
      mode: 'docked',
      side: 'right',
      open: false,
      width: 360,
      height: 300,
      x: 120,
      y: 120,
      minimized: false,
      fromBubble: false,
    },
    tools: 'bottom',
    canvas: 'framed',
  },
}

describe('OKLCH conversion', () => {
  it('round-trips sRGB colours', () => {
    for (const hex of ['#2068cb', '#007b8f', '#f5f6f7', '#111315', '#c73636']) {
      expect(oklchToHex(hexToOklch(hex))).toBe(hex)
    }
  })
})

describe('chrome tokens meet WCAG AA', () => {
  for (const theme of ['light', 'dark'] as const) {
    for (const tone of ['neutral', 'cool', 'warm'] as const) {
      it(`${theme} ${tone}: every text token reads at 4.5:1 on every surface`, () => {
        const v = chromeVars({ ...base, tone }, theme)
        const surfaces = ['--bg-window', '--canvas', '--surface', '--surface-2', '--surface-3'].map((k) => v[k] ?? '')
        for (const text of ['--text', '--text-2', '--text-3']) {
          for (const s of surfaces) expect(contrast(v[text] ?? '', s)).toBeGreaterThanOrEqual(4.5)
        }
      })
    }
    it(`${theme}: every accent preset reads at 4.5:1 on the surface and 3:1 on the canvas`, () => {
      for (const p of Object.values(ACCENT_PRESETS)) {
        expect(contrast(p[theme], GREYS[theme]['--surface'] ?? '')).toBeGreaterThanOrEqual(4.5)
        expect(contrast(p[theme], GREYS[theme]['--canvas'] ?? '')).toBeGreaterThanOrEqual(3)
      }
    })
    it(`${theme}: primary buttons put on-primary text at AA`, () => {
      const v = chromeVars(base, theme)
      const onPrimary = theme === 'light' ? '#ffffff' : '#0a0a0a'
      expect(contrast(v['--primary'] ?? '', onPrimary)).toBeGreaterThanOrEqual(4.5)
    })
  }
})

describe('custom accent', () => {
  it('reaches 4.5:1 on the surface and 3:1 on the canvas for every hue it says it can', () => {
    for (let hue = 0; hue < 360; hue += 15) {
      const r = customAccent(hue)
      if (!r.reachable) continue
      expect(contrast(r.light, '#ffffff')).toBeGreaterThanOrEqual(4.5)
      expect(contrast(r.light, '#f0f1f3')).toBeGreaterThanOrEqual(3)
      expect(contrast(r.dark, '#151515')).toBeGreaterThanOrEqual(4.5)
      expect(contrast(r.dark, '#0e0e0e')).toBeGreaterThanOrEqual(3)
    }
  })
  it('keeps the hue it was given', () => {
    const r = customAccent(140)
    expect(Math.abs(hexToOklch(r.light).h - 140)).toBeLessThan(4)
  })
})

describe('chrome tone', () => {
  it('leans cool greys toward blue and warm greys toward sand, keeping lightness', () => {
    const cool = hexToOklch(toneGrey('#edeff1', 'cool'))
    const warm = hexToOklch(toneGrey('#edeff1', 'warm'))
    expect(Math.abs(cool.h - 255)).toBeLessThan(10)
    expect(Math.abs(warm.h - 75)).toBeLessThan(10)
    expect(Math.abs(cool.l - hexToOklch('#edeff1').l)).toBeLessThan(0.01)
  })
  it('neutral leaves the greys untouched', () => {
    expect(toneGrey('#edeff1', 'neutral')).toBe('#edeff1')
  })
})

describe('Graphite', () => {
  it('uses ink for chrome but keeps canvas selection Cobalt', () => {
    const v = chromeVars({ ...base, accent: { preset: 'graphite', customHue: 0 } }, 'light')
    expect(v['--accent']).toBe('#111315')
    expect(v['--selection']).toBe(ACCENT_PRESETS.cobalt.light)
  })
})

describe('the OKLCH picker maths (D-156)', () => {
  it('reads hex, rgb and oklch, and writes them back', () => {
    const red = parseColor('#ff0000')
    expect(red).not.toBeNull()
    expect(formatHex(red as Oklcha)).toBe('#ff0000')
    expect(parseColor('rgb(255 0 0)')?.h).toBeCloseTo(red?.h ?? 0, 3)
    const ok = parseColor('oklch(0.62 0.19 259 / 0.5)') as Oklcha
    expect(ok.a).toBe(0.5)
    expect(formatOklch(ok)).toBe('oklch(0.62 0.19 259 / 0.5)')
    expect(formatHex(ok)).toMatch(/^#[0-9a-f]{8}$/)
    expect(parseColor('#11223380')?.a).toBeCloseTo(0.5, 2)
    expect(parseColor('var(--ink)')).toBeNull()
    expect(parseColor('nonsense')).toBeNull()
  })
  it('knows the sRGB gamut', () => {
    expect(oklchInGamut({ l: 0.6, c: 0.05, h: 250 })).toBe(true)
    expect(oklchInGamut({ l: 0.6, c: 0.35, h: 250 })).toBe(false)
  })
})
