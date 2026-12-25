// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Keyboard shortcuts people can change (D-251). Every handler keeps listening for its default
 * keys; `installKeys` turns a changed shortcut into those before any handler sees it, and holds
 * back the default it replaced. With nothing changed it does nothing. Kept on this computer.
 */

import { create } from 'zustand'
import { TOOLS } from './ui'

export interface Action {
  id: string
  label: string
  keys: string
  /** Works while typing in a field too (Ctrl shortcuts of the window itself). */
  always?: true
}

const always = true as const
export const ACTIONS: { title: string; rows: Action[] }[] = [
  { title: 'Tools', rows: TOOLS.map((t) => ({ id: `tool.${t.id}`, label: t.label, keys: t.key })) },
  {
    title: 'Files and projects',
    rows: [
      { id: 'file.new', label: 'New file', keys: 'Ctrl T', always },
      { id: 'file.close', label: 'Close file', keys: 'Ctrl W', always },
      { id: 'project.switch', label: 'Switch project', keys: 'Ctrl P', always },
      { id: 'project.new', label: 'New project, on Home', keys: 'Ctrl N', always },
      { id: 'home.sidebar', label: 'Sidebar, on Home', keys: 'Ctrl B', always },
    ],
  },
  {
    title: 'Editing',
    rows: [
      { id: 'edit.undo', label: 'Undo', keys: 'Ctrl Z' },
      { id: 'edit.redo', label: 'Redo', keys: 'Ctrl Shift Z' },
      { id: 'edit.duplicate', label: 'Duplicate', keys: 'Ctrl D' },
      { id: 'edit.all', label: 'Select all', keys: 'Ctrl A' },
      { id: 'edit.find', label: 'Find and replace', keys: 'Ctrl F' },
      { id: 'edit.insert', label: 'Insert component', keys: 'Ctrl Alt K', always },
    ],
  },
  {
    title: 'View',
    rows: [
      { id: 'view.palette', label: 'Command palette', keys: 'Ctrl K', always },
      { id: 'view.dock', label: 'Agent dock', keys: 'Ctrl J', always },
      { id: 'agent.ask', label: 'Ask an agent about the selection', keys: 'Ctrl L', always },
      { id: 'agent.grab', label: 'Grab layer for agent', keys: 'Ctrl Shift G', always },
      { id: 'view.mirror', label: 'Live browser mirror', keys: 'Shift Space' },
      { id: 'view.panels', label: 'Hide or show panels', keys: 'Ctrl \\', always },
      { id: 'view.notes', label: 'Show or hide annotations', keys: 'Shift C' },
      { id: 'view.rulers', label: 'Rulers', keys: 'Shift R' },
      { id: 'view.timeline', label: 'Timeline', keys: 'Shift T' },
      { id: 'view.in', label: 'Zoom in', keys: 'Ctrl =' },
      { id: 'view.out', label: 'Zoom out', keys: 'Ctrl -' },
      { id: 'view.100', label: 'Zoom to 100%', keys: 'Ctrl 0' },
      { id: 'view.fit', label: 'Zoom to fit', keys: 'F' },
      { id: 'view.selection', label: 'Zoom to selection', keys: 'Shift F' },
      { id: 'app.settings', label: 'Settings', keys: 'Ctrl ,', always },
    ],
  },
]

/** Keys that stay: the clipboard is Windows', and the rest are held or work with other keys. */
export const FIXED: { title: string; rows: [string, string][] } = {
  title: 'Always the same',
  rows: [
    ['Copy, cut, paste', 'Ctrl C / X / V'],
    ['Delete selection', 'Del'],
    ['Zoom in at the pointer', 'Hold Z, click'],
    ['Zoom out at the pointer', 'Hold Z, Alt click'],
    ['Zoom to an area', 'Hold Z, drag'],
    ['Pan', 'Hold Space, drag'],
    ['Go to file 1–9', 'Ctrl 1–9'],
    ['Next file', 'Ctrl Tab'],
  ],
}

const ALL = ACTIONS.flatMap((g) => g.rows)
const RESERVED = new Set([
  ...['C', 'X', 'V', 'Y', 'Tab', 'Shift Tab', 'Enter', 'Shift V', 'F4'].map((k) => `Ctrl ${k}`),
  ...Array.from({ length: 9 }, (_, i) => `Ctrl ${i + 1}`),
  ...['Z', 'Alt Z', 'Space', 'Tab', 'Shift Tab', 'Alt F4', 'Alt Tab', 'Shift Enter'],
])
const PLAIN = /^(Shift )?(Esc|Enter|Backspace|Del|Up|Down|Left|Right|Home|End|PageUp|PageDown)$/

/** Physical keys whose character changes with Shift, and the key each one is named after. */
const CODES: Record<string, string> = {
  Equal: '=',
  Minus: '-',
  Comma: ',',
  Period: '.',
  Slash: '/',
  Backslash: '\\',
  Semicolon: ';',
  Quote: "'",
  BracketLeft: '[',
  BracketRight: ']',
  Backquote: '`',
  Space: 'Space',
}
const NAMES: Record<string, string> = {
  Escape: 'Esc',
  Delete: 'Del',
  ArrowUp: 'Up',
  ArrowDown: 'Down',
  ArrowLeft: 'Left',
  ArrowRight: 'Right',
  ' ': 'Space',
}

type Press = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>

/** A key press as it is written: "Ctrl Shift Z". Null while only modifiers are down. */
export function chord(e: Press): string | null {
  if (['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'Dead', 'Process', 'Unidentified'].includes(e.key)) return null
  // Letters follow the keyboard's layout; with Alt or a non-Latin layout, the key's position.
  const letter = /^[a-z]$/i.test(e.key) ? e.key.toUpperCase() : /^Key([A-Z])$/.exec(e.code)?.[1]
  const key =
    letter ?? /^Digit(\d)$/.exec(e.code)?.[1] ?? NAMES[e.key] ?? CODES[e.code] ?? (e.key.length > 1 ? e.key : null)
  if (!key) return null
  return [e.ctrlKey || e.metaKey ? 'Ctrl' : '', e.altKey ? 'Alt' : '', e.shiftKey ? 'Shift' : '', key]
    .filter(Boolean)
    .join(' ')
}

/** The event a default shortcut would have sent. */
function press(keys: string): KeyboardEventInit {
  const parts = keys.split(' ')
  const k = parts.pop() ?? ''
  const shift = parts.includes('Shift')
  const code = /^[A-Z]$/.test(k)
    ? `Key${k}`
    : /^\d$/.test(k)
      ? `Digit${k}`
      : (Object.entries(CODES).find(([, v]) => v === k)?.[0] ?? k)
  const key = k === 'Space' ? ' ' : /^[A-Z]$/.test(k) && !shift ? k.toLowerCase() : k
  return { key, code, ctrlKey: parts.includes('Ctrl'), altKey: parts.includes('Alt'), shiftKey: shift }
}

/** What people changed: action id to keys, or '' when it has none. */
type Custom = Record<string, string>

const KEY = 'beryl.keys'
function load(): Custom {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Record<string, unknown>
    return Object.fromEntries(
      Object.entries(v).filter(
        (x): x is [string, string] => typeof x[1] === 'string' && ALL.some((a) => a.id === x[0]),
      ),
    )
  } catch {
    return {}
  }
}

interface KeysState {
  custom: Custom
  /** Gives an action new keys; whichever action had them loses them. */
  bind: (id: string, keys: string) => void
  /** Back to the default, or all of them. An action that took that default loses it. */
  reset: (id?: string) => void
}

const keysIn = (custom: Custom, a: Action) => custom[a.id] ?? a.keys

export const useKeys = create<KeysState>((set, get) => {
  const save = (custom: Custom) => {
    set({ custom })
    try {
      localStorage.setItem(KEY, JSON.stringify(custom))
    } catch {}
  }
  const bind = (id: string, keys: string) => {
    const next = { ...get().custom }
    for (const a of ALL) if (keys && a.id !== id && keysIn(next, a) === keys) next[a.id] = ''
    if (ALL.find((a) => a.id === id)?.keys === keys) delete next[id]
    else next[id] = keys
    save(next)
  }
  return {
    custom: load(),
    bind,
    reset: (id) => (id ? bind(id, ALL.find((a) => a.id === id)?.keys ?? '') : save({})),
  }
})

/** The action that has these keys now, other than `but`. */
export function takenBy(keys: string, but?: string): Action | null {
  const { custom } = useKeys.getState()
  return ALL.find((a) => a.id !== but && keysIn(custom, a) === keys) ?? null
}

/** Why these keys cannot be a shortcut, or null when they can. */
export function refused(keys: string, a: Action): string | null {
  if (RESERVED.has(keys) || PLAIN.test(keys)) return `${keys} is always the same in Beryl`
  if (a.always && !/^(Ctrl|Alt)\b/.test(keys) && !/^F\d+$/.test(keys)) return 'This one needs Ctrl or Alt'
  return null
}

/** Default keys as they are now, for tooltips and menus: what is not a default is shown as given. */
export function shownKeys(custom: Custom, keys: string): string {
  const k = keys.replaceAll('+', ' ').replace(/ {2}$/, ' =').trim()
  const a = ALL.find((x) => x.keys === k)
  return a && custom[a.id] !== undefined ? (custom[a.id] ?? '') : keys
}

let replaying = false

/** Runs before every other key handler. Call once, at start. */
export function installKeys() {
  window.addEventListener(
    'keydown',
    (e) => {
      const { custom } = useKeys.getState()
      if (replaying || !Object.keys(custom).length) return
      const t = e.target as HTMLElement | null
      // Settings is listening for the new keys.
      if (t?.closest?.('[data-key-capture]')) return
      const keys = chord(e)
      if (!keys) return
      const typing = !!t && (/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) || t.isContentEditable)
      const mine = ALL.find((a) => custom[a.id] === keys)
      if (mine && (!typing || mine.always)) {
        e.preventDefault()
        e.stopImmediatePropagation()
        replaying = true
        try {
          ;(t ?? window).dispatchEvent(
            new KeyboardEvent('keydown', { ...press(mine.keys), bubbles: true, cancelable: true, repeat: e.repeat }),
          )
        } finally {
          replaying = false
        }
        return
      }
      const was = ALL.find((a) => a.keys === keys)
      if (was && custom[was.id] !== undefined && (!typing || was.always)) {
        e.preventDefault()
        e.stopImmediatePropagation()
      }
    },
    true,
  )
}
