// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Motion (D-160): named keyframes a layer's `animation` plays. The app reads built-ins and project
 * motions from the design system; the browser preview carries the built-ins itself. Also the
 * `animation` shorthand split into the fields the inspector shows, and put back together.
 */

import type { Motion_Serialize as Motion } from '../bindings'

export type { Motion }

/** The same list as `core/motion.rs` BUILTIN, for the browser preview. */
export const BUILTIN_MOTIONS: Motion[] = (
  [
    ['fade-in', 'from{opacity:0}to{opacity:1}', 'Entrance: fades in'],
    [
      'rise',
      'from{opacity:0;transform:translateY(12px)}to{opacity:1;transform:none}',
      'Entrance: fades in rising 12px',
    ],
    ['scale-in', 'from{opacity:0;transform:scale(.94)}to{opacity:1;transform:none}', 'Entrance: grows in from 94%'],
    [
      'slide-in',
      'from{opacity:0;transform:translateX(-16px)}to{opacity:1;transform:none}',
      'Entrance: slides in from the left',
    ],
    ['pulse', '0%,100%{transform:scale(1)}50%{transform:scale(1.06)}', 'Loop: breathes 6% larger'],
    ['float', '0%,100%{transform:translateY(0)}50%{transform:translateY(-6px)}', 'Loop: floats 6px up and down'],
    ['spin', 'to{transform:rotate(360deg)}', 'Loop: one full turn (loaders)'],
    ['blink', '0%,100%{opacity:1}50%{opacity:.35}', 'Loop: dims to 35% (typing, live)'],
    [
      'shimmer',
      'from{background-position:-200% 0}to{background-position:200% 0}',
      'Loop: moves a wide gradient across (skeletons)',
    ],
    [
      'wiggle',
      '0%,100%{transform:rotate(0)}25%{transform:rotate(-4deg)}75%{transform:rotate(4deg)}',
      'Attention: a small shake',
    ],
    [
      'bar',
      '0%{transform:scaleX(.08)}60%{transform:scaleX(1)}100%{transform:scaleX(1);opacity:0}',
      'Loop: fills a bar from the left (progress)',
    ],
  ] as const
).map(([name, keyframes, note]) => ({ name, keyframes, note, builtin: true }))

export const motionsCss = (motions: Motion[]) => motions.map((m) => `@keyframes ${m.name}{${m.keyframes}}`).join('')

export type Repeat = 'once' | 'loop' | 'alternate'

export interface Animation {
  name: string
  /** Milliseconds. */
  duration: number
  delay: number
  easing: string
  repeat: Repeat
}

const TIME = /^(-?[\d.]+)(ms|s)$/
const EASE = /^(ease|ease-in|ease-out|ease-in-out|linear|step-start|step-end|cubic-bezier\(.*\)|steps\(.*\)|var\(.*\))$/

/** Splits a value on spaces outside parentheses. */
function words(v: string): string[] {
  const out: string[] = []
  let depth = 0
  let cur = ''
  for (const c of v.trim()) {
    if (c === '(') depth++
    if (c === ')') depth--
    if (c === ' ' && depth === 0) {
      if (cur) out.push(cur)
      cur = ''
    } else cur += c
  }
  if (cur) out.push(cur)
  return out
}

/** The first animation of an `animation` value, or null when it names no motion. */
export function parseAnimation(value: string | undefined, names: string[]): Animation | null {
  if (!value || value === 'none') return null
  const first = value.split(/,(?![^(]*\))/)[0] ?? ''
  const a: Animation = { name: '', duration: 400, delay: 0, easing: 'ease', repeat: 'once' }
  let times = 0
  let infinite = false
  for (const w of words(first)) {
    const t = TIME.exec(w)
    if (t) {
      const ms = Number(t[1]) * (t[2] === 's' ? 1000 : 1)
      if (times++ === 0) a.duration = ms
      else a.delay = ms
    } else if (EASE.test(w)) a.easing = w
    else if (w === 'infinite') infinite = true
    else if (w === 'alternate' || w === 'alternate-reverse') a.repeat = 'alternate'
    else if (names.includes(w)) a.name = w
    else if (!/^(\d+|normal|reverse|both|forwards|backwards|none|running|paused)$/.test(w) && !a.name) a.name = w
  }
  if (!a.name) return null
  if (a.repeat === 'alternate' && !infinite) a.repeat = 'once'
  else if (infinite && a.repeat !== 'alternate') a.repeat = 'loop'
  return a
}

const time = (ms: number) => (ms % 1000 === 0 && ms !== 0 ? `${ms / 1000}s` : `${Math.round(ms)}ms`)

export function animationValue(a: Animation): string {
  const parts = [a.name, time(a.duration), a.easing]
  if (a.delay) parts.push(time(a.delay))
  if (a.repeat === 'loop') parts.push('infinite')
  if (a.repeat === 'alternate') parts.push('infinite', 'alternate')
  parts.push('both')
  return parts.join(' ')
}

/** Loops keep running; entrances play once. A sensible repeat for a newly chosen motion. */
export const defaultRepeat = (m: Motion | undefined): Repeat => (m?.note.startsWith('Loop') ? 'loop' : 'once')
