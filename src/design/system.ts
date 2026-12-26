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
  type Mode,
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

export type { Mode, Screen, Token, TypeStyle }

export interface DesignSystem {
  tokens: Token[]
  screens: Screen[]
  /** The project's own modes, beside light and dark (D-246). */
  modes: Mode[]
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

/** The custom properties every frame gets: light on `:root`, each other mode under `[data-b-theme]`. */
export function tokensCss(tokens: Token[], modes: Mode[] = []): string {
  let light = ''
  let dark = ''
  const own = modes.map((m) => ({ id: m.id, css: '' }))
  for (const t of [...tokens].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))) {
    light += `--${t.name}:${t.light};`
    if (t.typography) light += `--${t.name}-tracking:${t.typography.tracking.trim() || 'normal'};`
    if (t.dark) dark += `--${t.name}:${t.dark};`
    for (const m of own) if (t.modes?.[m.id]) m.css += `--${t.name}:${t.modes[m.id]};`
  }
  return (
    (light ? `:root{${light}}` : '') +
    (dark ? `[data-b-theme="dark"]{${dark}}` : '') +
    own.map((m) => (m.css ? `[data-b-theme="${m.id}"]{${m.css}}` : '')).join('')
  )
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
      modes: {},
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
  const modes: Record<string, string> = {}
  for (const [id, raw] of Object.entries(t.modes ?? {})) {
    const v = raw?.trim()
    if (!v) continue
    if (/[{};<>]/.test(v)) throw new Error(`"${v}" is not a token value`)
    if (t.kind === 'color' && !colourOk(v)) throw new Error(`"${v}" is not a colour`)
    if (t.kind === 'number' && Number.isNaN(Number(v))) throw new Error(`"${v}" is not a number`)
    modes[id] = v
  }
  return {
    name,
    kind: t.kind,
    light,
    dark,
    modes,
    typography: null,
    group: t.group?.trim() || null,
    description: t.description?.trim() || null,
    updated: Date.now(),
    by: 'user',
  }
}

// ---------- the preview's in-memory copy ----------

const memory = new Map<string, { tokens: Token[]; screens: Screen[] | null; modes: Mode[] }>()
const mem = (p: string) => {
  let m = memory.get(p)
  if (!m) {
    m = { tokens: [], screens: null, modes: [] }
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
    modes: m.modes,
    css: tokensCss(tokens, m.modes) + statesCss(components) + motionsCss(BUILTIN_MOTIONS),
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
    if (was && was !== t.name) {
      if (m.tokens.some((x) => x.name === t.name)) throw new Error(`there is already a token named ${t.name}`)
      const { renameVar } = await import('../doc/preview')
      m.tokens = renameVar(m.tokens, was, t.name)
    }
    m.tokens = [...m.tokens.filter((x) => x.name !== t.name && x.name !== was), t]
    return t
  },
  async removeToken(project: string, name: string) {
    if (inTauri) return commands.tokenRemove(project, name)
    const m = mem(project)
    m.tokens = m.tokens.filter((x) => x.name !== name)
  },
  async putMode(project: string, id: string | null, name: string): Promise<Mode> {
    if (inTauri) return commands.modePut(project, id, name)
    const m = mem(project)
    const made = name
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-|-$/g, '')
    if (!made) throw new Error(`"${name}" is not a mode name: use letters or digits`)
    if (made === 'light' || made === 'dark') throw new Error(`${made} is built in`)
    if (!id && m.modes.some((x) => x.id === made)) throw new Error(`there is already a mode named ${name.trim()}`)
    const mode: Mode = {
      id: id ?? made,
      name: name.trim(),
      order: m.modes.find((x) => x.id === id)?.order ?? m.modes.length,
    }
    m.modes = [...m.modes.filter((x) => x.id !== mode.id), mode].sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
    return mode
  },
  async removeMode(project: string, id: string) {
    if (inTauri) return commands.modeRemove(project, id)
    const m = mem(project)
    m.modes = m.modes.filter((x) => x.id !== id)
    m.tokens = m.tokens.map((t) => {
      const { [id]: _, ...modes } = t.modes ?? {}
      return { ...t, modes }
    })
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

/** The newest load of each project: an earlier one that answers later never replaces it. */
const loads = new Map<string, number>()

export const useDesign = create<DesignState>((set) => ({
  byProject: {},
  async load(project) {
    const n = (loads.get(project) ?? 0) + 1
    loads.set(project, n)
    const sys = await designApi.system(project)
    if (loads.get(project) === n) set((s) => ({ byProject: { ...s.byProject, [project]: sys } }))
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
  modes: [],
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

const VAR_REF = /var\(\s*--([a-z0-9-]+)/g

/**
 * Only the font/typography token families actually referenced via `var(--...)` by `nodes`
 * (including transitive token aliases), so frames do not load unused project fonts.
 */
export function usedTokenFamilies(
  nodes: readonly {
    style: [string, string][]
    attrs: [string, string][]
    text: { marks?: Record<string, string> }[]
    svg: string | null
  }[],
  tokens: readonly Token[],
): string[] {
  const familyByToken = new Map<string, string>()
  const byName = new Map<string, Token>()
  for (const t of tokens) {
    byName.set(t.name, t)
    const v = (t.kind === 'typography' ? t.typography?.family : t.kind === 'font' ? t.light : '') ?? ''
    const first = v
      .split(',')[0]
      ?.trim()
      .replace(/^["']|["']$/g, '')
    if (first && !first.startsWith('var(')) familyByToken.set(t.name, first)
  }
  if (!familyByToken.size) return []
  const refs = new Set<string>()
  const scan = (val: string, into: string[] | null = null) => {
    if (!val.includes('var(--')) return
    VAR_REF.lastIndex = 0
    for (let m = VAR_REF.exec(val); m; m = VAR_REF.exec(val)) {
      const name = m[1]
      if (name && !refs.has(name)) {
        refs.add(name)
        into?.push(name)
      }
    }
  }
  for (const n of nodes) {
    for (const [, v] of n.style) scan(v)
    for (const [, v] of n.attrs) scan(v)
    for (const r of n.text) {
      const span = r.marks?.span
      if (span) scan(span)
    }
    if (n.svg) scan(n.svg)
  }
  if (!refs.size) return []
  // Follow token-to-token aliases (e.g. --font-body -> var(--font-sans)), cycle-safe.
  const queue = [...refs]
  while (queue.length) {
    const name = queue.pop()
    const t = name ? byName.get(name) : undefined
    if (!t) continue
    scan(t.light, queue)
    if (t.dark) scan(t.dark, queue)
  }
  const out = new Set<string>()
  for (const name of refs) {
    const f = familyByToken.get(name)
    if (f) out.add(f)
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
    // Asked for, even if the first answer is still on its way: an agent sets tokens right after it
    // makes a project, and that change must not be missed.
    if (!loads.has(project)) return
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
