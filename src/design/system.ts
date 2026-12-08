// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The project's design system as the views see it (D-156): tokens with light and dark values,
 * typography tokens and the screens frames are made for. The desktop app keeps it in the project
 * doc (Rust); the browser preview keeps an in-memory copy with the same rules.
 */

import { create } from 'zustand'
import type { Dials } from '../bindings'
import {
  commands,
  type Screen_Serialize as Screen,
  type Token_Serialize as Token,
  type Token_Deserialize,
  type TypeStyle_Serialize as TypeStyle,
} from '../bindings'
import { inTauri } from '../state/settings'
import { statesCss } from './componentEngine'
import { type Component, type Library, previewComponentList } from './components'
import { BUILTIN_MOTIONS, type Motion, motionsCss } from './motion'
import { previewTastes, type Taste } from './taste'

export type { Screen, Token, TypeStyle }

export interface DesignSystem {
  tokens: Token[]
  screens: Screen[]
  css: string
  components: Component[]
  libraries: Library[]
  tastes: Taste[]
  motions: Motion[]
  /** Dial panels, one per frame (D-163). */
  dials: Dials[]
}

export const DEFAULT_SCREENS: Screen[] = [
  { id: 'phone', name: 'Phone', width: 390, height: 844, order: 0 },
  { id: 'tablet', name: 'Tablet', width: 834, height: 1194, order: 1 },
  { id: 'desktop', name: 'Desktop', width: 1440, height: 900, order: 2 },
]

const TOKEN_NAME = /^[a-z][a-z0-9-]{0,63}$/

export function tokenName(raw: string): string | null {
  const n = raw.trim().replace(/^--/, '')
  return TOKEN_NAME.test(n) ? n : null
}

/** `font` shorthand for a typography token (as Rust writes it). */
export function fontShorthand(t: TypeStyle): string {
  const fam = t.family.trim()
  const f = /[,"']/.test(fam) ? fam : fam.includes(' ') ? `"${fam}", sans-serif` : `${fam}, sans-serif`
  return `${t.weight.trim()} ${t.size.trim()}/${t.lineHeight.trim() || 'normal'} ${f}`
}

/** The custom properties every frame gets: light on `:root`, dark under `[data-b-theme="dark"]`. */
export function tokensCss(tokens: Token[]): string {
  let light = ''
  let dark = ''
  for (const t of [...tokens].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))) {
    light += `--${t.name}:${t.light};`
    if (t.typography) light += `--${t.name}-tracking:${t.typography.tracking.trim() || 'normal'};`
    if (t.dark) dark += `--${t.name}:${t.dark};`
  }
  return (light ? `:root{${light}}` : '') + (dark ? `[data-b-theme="dark"]{${dark}}` : '')
}

/** A colour CSS understands (the preview's check; Rust checks with lightningcss). */
function colourOk(v: string): boolean {
  if (typeof CSS === 'undefined' || !CSS.supports) return v.trim().length > 0
  return CSS.supports('color', v) || v.includes('var(--')
}

/** The preview's version of Rust's `design::validate`. */
export function checkToken(t: Token_Deserialize): Token {
  const name = tokenName(t.name)
  if (!name) throw new Error(`"${t.name}" is not a token name: use lowercase letters, digits and dashes`)
  if (t.kind === 'typography') {
    const ty = t.typography
    if (!ty?.family.trim() || !ty.size.trim() || !ty.weight.trim())
      throw new Error('a typography token needs its family, size and weight')
    const typography = { ...ty, lineHeight: ty.lineHeight.trim() || 'normal', tracking: ty.tracking ?? '' }
    return {
      name,
      kind: 'typography',
      light: fontShorthand(typography),
      dark: null,
      typography,
      group: t.group?.trim() || null,
      description: t.description?.trim() || null,
      updated: Date.now(),
      by: 'user',
    }
  }
  const light = (t.light ?? '').trim()
  const dark = t.dark?.trim() || null
  if (!light) throw new Error('a token needs a value')
  if (/[{};<>]/.test(light) || (dark && /[{};<>]/.test(dark))) throw new Error(`"${light}" is not a token value`)
  if (t.kind === 'color' && (!colourOk(light) || (dark && !colourOk(dark))))
    throw new Error(`"${!colourOk(light) ? light : dark}" is not a colour`)
  if (t.kind === 'number' && (Number.isNaN(Number(light)) || (dark && Number.isNaN(Number(dark)))))
    throw new Error(`"${light}" is not a number`)
  return {
    name,
    kind: t.kind,
    light,
    dark,
    typography: null,
    group: t.group?.trim() || null,
    description: t.description?.trim() || null,
    updated: Date.now(),
    by: 'user',
  }
}

// ---------- the preview's in-memory copy ----------

const memory = new Map<string, { tokens: Token[]; screens: Screen[] | null }>()
const mem = (p: string) => {
  let m = memory.get(p)
  if (!m) {
    m = { tokens: [], screens: null }
    memory.set(p, m)
  }
  return m
}
const previewSystem = (p: string): DesignSystem => {
  const m = mem(p)
  const tokens = [...m.tokens].sort((a, b) => (a.name < b.name ? -1 : 1))
  const components = previewComponentList()
  return {
    tokens,
    screens: m.screens ?? DEFAULT_SCREENS,
    css: tokensCss(tokens) + statesCss(components) + motionsCss(BUILTIN_MOTIONS),
    components,
    libraries: [],
    tastes: [...previewTastes(p)].sort((a, b) => a.name.localeCompare(b.name)),
    motions: BUILTIN_MOTIONS,
    dials: [...(previewDials.get(p)?.values() ?? [])],
  }
}

/** The preview's dial panels (agents write them in the app; tests put them here). */
export const previewDials = new Map<string, Map<string, Dials>>()

export const THEME_KIND = 'beryl-theme'

export const designApi = {
  async system(project: string): Promise<DesignSystem> {
    return inTauri ? commands.designSystem(project) : previewSystem(project)
  },
  async putToken(project: string, token: Token_Deserialize, was?: string | null): Promise<Token> {
    if (inTauri) return commands.tokenPut(project, token, was ?? null)
    const t = checkToken(token)
    const m = mem(project)
    m.tokens = [...m.tokens.filter((x) => x.name !== t.name && x.name !== was), t]
    return t
  },
  async removeToken(project: string, name: string) {
    if (inTauri) return commands.tokenRemove(project, name)
    const m = mem(project)
    m.tokens = m.tokens.filter((x) => x.name !== name)
  },
  async setScreens(project: string, screens: Screen[]): Promise<Screen[]> {
    if (inTauri) return commands.screensSet(project, screens)
    for (const s of screens)
      if (!s.name.trim() || !((s.width ?? 0) >= 1 && (s.width ?? 0) <= 20000))
        throw new Error(`"${s.name}" is not a usable screen`)
    mem(project).screens = screens.length ? screens : null
    return previewSystem(project).screens
  },
  async copyTheme(project: string): Promise<string> {
    if (inTauri) return commands.themeCopy(project)
    const s = previewSystem(project)
    return JSON.stringify({ kind: THEME_KIND, version: 1, tokens: s.tokens, screens: s.screens }, null, 2)
  },
  async pasteTheme(project: string, text: string, replace: boolean): Promise<string[]> {
    if (inTauri) return commands.themePaste(project, text, replace)
    let theme: { kind?: string; tokens?: Token_Deserialize[]; screens?: Screen[] }
    try {
      theme = JSON.parse(text)
    } catch {
      throw new Error('That is not a Beryl theme.')
    }
    if (theme.kind !== THEME_KIND || !Array.isArray(theme.tokens)) throw new Error('That is not a Beryl theme.')
    const incoming = theme.tokens.map(checkToken)
    const m = mem(project)
    const removed = replace ? m.tokens.filter((t) => !incoming.some((i) => i.name === t.name)).map((t) => t.name) : []
    const kept = replace ? [] : m.tokens.filter((t) => !incoming.some((i) => i.name === t.name))
    m.tokens = [...kept, ...incoming]
    if (theme.screens?.length) m.screens = theme.screens
    return removed
  },
}

// ---------- the store ----------

interface DesignState {
  /** The design system of each open project. */
  byProject: Record<string, DesignSystem>
  load: (project: string) => Promise<DesignSystem>
}

export const useDesign = create<DesignState>((set) => ({
  byProject: {},
  async load(project) {
    const sys = await designApi.system(project)
    set((s) => ({ byProject: { ...s.byProject, [project]: sys } }))
    return sys
  },
}))

/** Runs a change, then re-reads the project's design system so every view follows. */
export async function changeDesign<T>(project: string, f: () => Promise<T>): Promise<T> {
  const out = await f()
  await useDesign.getState().load(project)
  return out
}

const EMPTY: DesignSystem = {
  tokens: [],
  screens: DEFAULT_SCREENS,
  css: '',
  components: [],
  libraries: [],
  tastes: [],
  motions: BUILTIN_MOTIONS,
  dials: [],
}

/** The design system of a project (empty until it loads). */
export function useSystem(project: string | null | undefined): DesignSystem {
  return useDesign((s) => (project ? (s.byProject[project] ?? EMPTY) : EMPTY))
}

/** Families named by font and typography tokens, so frames get their faces. */
export function tokenFamilies(tokens: Token[]): string[] {
  const out = new Set<string>()
  for (const t of tokens) {
    const v = (t.kind === 'typography' ? t.typography?.family : t.kind === 'font' ? t.light : '') ?? ''
    const first = v
      .split(',')[0]
      ?.trim()
      .replace(/^["']|["']$/g, '')
    if (first) out.add(first)
  }
  return [...out]
}

const MEMORY_MAPS = ['brief', 'pins', 'decisions', 'guidelines', 'rules']

let listening = false
/** Follows `design-changed` from commands, agents and peers (desktop app only). */
export async function listenDesign() {
  if (!inTauri || listening) return
  listening = true
  const { listen } = await import('@tauri-apps/api/event')
  const { useMemory } = await import('./memory')
  await listen<{ project: string; what: string }>('design-changed', (e) => {
    const { project, what } = e.payload
    if (!useDesign.getState().byProject[project]) return
    if (what === 'tokens' || what === 'screens') void useDesign.getState().load(project)
    else if (MEMORY_MAPS.includes(what)) void useMemory.getState().load(project)
    else void useDesign.getState().load(project)
  })
}

let started = false
/** Loads the open project's design system whenever a project opens, and follows changes. */
export async function ensureDesign() {
  if (started) return
  started = true
  const { useDoc } = await import('../doc/store')
  const { useMemory } = await import('./memory')
  const load = (id: string) => {
    void useDesign.getState().load(id)
    void useMemory.getState().load(id)
  }
  useDoc.subscribe((d, p) => {
    if (d.project?.id && d.project.id !== p.project?.id) load(d.project.id)
  })
  const id = useDoc.getState().project?.id
  if (id) load(id)
  await listenDesign()
}
