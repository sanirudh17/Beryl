// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Settings store. Rust owns the settings (app.db); this mirrors them and writes back
 * through `update_settings`. Outside Tauri (browser preview, Playwright) it keeps them in
 * localStorage and accepts `?theme=` / `?material=` overrides for screenshots.
 */

import { create } from 'zustand'
import { commands, events } from '../bindings'
import type { AppearanceEnv, Settings } from '../ui/theme'

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const DEFAULT_SETTINGS: Settings = {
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
  // The browser preview skips the welcome unless `?onboarding` asks for it (Rust's default is false).
  onboarded: true,
  scrollZooms: true,
  libraryWithoutAsking: false,
  agentDrafts: false,
  coreSkills: ['impeccable', 'taste', 'ui-ux-pro-max'],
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

/** A Windows 11 machine with glass available, for browser previews. */
const PREVIEW_ENV: AppearanceEnv = {
  systemDark: false,
  osBuild: 26100,
  transparency: true,
  batterySaver: false,
  highContrast: false,
  glassBlocker: null,
}

const LS_KEY = 'beryl.settings'

function mergeDefaults(partial: Partial<Settings> | null | undefined): Settings {
  const p = partial ?? {}
  return {
    ...DEFAULT_SETTINGS,
    ...p,
    accent: { ...DEFAULT_SETTINGS.accent, ...p.accent },
    canvasBg: { ...DEFAULT_SETTINGS.canvasBg, ...p.canvasBg },
    panels: {
      ...DEFAULT_SETTINGS.panels,
      ...p.panels,
      dock: { ...DEFAULT_SETTINGS.panels.dock, ...p.panels?.dock },
    },
  }
}

function previewSettings(): Settings {
  let stored: Partial<Settings> | null = null
  try {
    stored = JSON.parse(localStorage.getItem(LS_KEY) ?? 'null')
  } catch {
    stored = null
  }
  const s = mergeDefaults(stored)
  const q = new URLSearchParams(location.search)
  const theme = q.get('theme')
  const material = q.get('material')
  if (theme === 'light' || theme === 'dark' || theme === 'system') s.theme = theme
  if (material === 'solid' || material === 'glass') s.material = material
  if (q.has('onboarding')) s.onboarded = false
  return s
}

interface SettingsState {
  settings: Settings
  env: AppearanceEnv | null
  loaded: boolean
  /** Applies a change immediately and persists it; Rust's copy wins if the write fails. */
  update: (fn: (s: Settings) => Settings) => void
  init: () => Promise<void>
}

/** The last write to Rust; Glass waits on it so the page never goes clear before Acrylic is up. */
export let lastSave: Promise<unknown> = Promise.resolve()

export const useSettings = create<SettingsState>((set, get) => ({
  settings: DEFAULT_SETTINGS,
  env: null,
  loaded: false,
  update: (fn) => {
    const next = fn(structuredClone(get().settings))
    set({ settings: next })
    if (inTauri) {
      lastSave = commands.updateSettings(next).catch(async (err: unknown) => {
        console.error('settings were not saved', err)
        set({ settings: mergeDefaults(await commands.getSettings()) })
      })
    } else {
      localStorage.setItem(LS_KEY, JSON.stringify(next))
    }
  },
  init: async () => {
    if (!inTauri) {
      const q = new URLSearchParams(location.search)
      set({
        settings: previewSettings(),
        env: { ...PREVIEW_ENV, systemDark: q.get('system') === 'dark' },
        loaded: true,
      })
      return
    }
    const [settings, env] = await Promise.all([commands.getSettings(), commands.getAppearanceEnv()])
    set({ settings: mergeDefaults(settings), env, loaded: true })
    await events.settingsChanged.listen((e) => set({ settings: mergeDefaults(e.payload) }))
    await events.appearanceEnvChanged.listen((e) => set({ env: e.payload }))
  },
}))
