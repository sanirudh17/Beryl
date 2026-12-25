// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Keyframes as tracks (D-272): the body of an `@keyframes` rule taken apart by property, edited,
 * and put back. A `transform` is split into `translate`, `rotate` and `scale`, which CSS moves
 * independently, so each can have its own times.
 */

export interface Step {
  /** Percent of the duration. */
  at: number
  decls: [string, string][]
}
export interface Key {
  at: number
  value: string
}

export const EASE = 'animation-timing-function'
const round = (n: number) => Math.round(n * 100) / 100
const near = (a: number, b: number) => Math.abs(a - b) < 0.02

export function parseSteps(body: string): Step[] {
  const out: Step[] = []
  for (const m of body.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const decls = (m[2] ?? '')
      .split(/;(?![^(]*\))/)
      .map((d): [string, string] => {
        const i = d.indexOf(':')
        return [d.slice(0, i).trim(), d.slice(i + 1).trim()]
      })
      .filter(([k, v]) => k && v)
    for (const sel of (m[1] ?? '').split(',')) {
      const s = sel.trim()
      const at = s === 'from' ? 0 : s === 'to' ? 100 : Number.parseFloat(s)
      if (!Number.isFinite(at)) continue
      const same = out.find((x) => near(x.at, at))
      if (same) same.decls = [...same.decls.filter(([k]) => !decls.some(([d]) => d === k)), ...decls]
      else out.push({ at, decls: [...decls] })
    }
  }
  return out.sort((a, b) => a.at - b.at)
}

export const stepsCss = (steps: Step[]) =>
  steps
    .filter((s) => s.decls.some(([k]) => k !== EASE))
    .map((s) => `${round(s.at)}%{${s.decls.map(([k, v]) => `${k}:${v}`).join(';')}}`)
    .join('')

const PX = (v: string) => (/^-?0*\.?0*$/.test(v) ? '0px' : v)
const DEG = (v: string) => (/^-?[\d.]+$/.test(v) ? `${v}deg` : v)

/** One transform as independent properties, or null when it holds something else (a skew, 3D). */
function split(transform: string): Record<string, string> | null {
  if (transform === 'none') return {}
  const out: Record<string, string> = {}
  let rest = transform
  for (const [whole, fn, args = ''] of transform.matchAll(/([\w]+)\(([^()]*)\)/g)) {
    rest = rest.replace(whole, '')
    const [a = '0', b] = args.split(',').map((x) => x.trim())
    if (fn === 'translate' && !out.translate) out.translate = `${PX(a)} ${PX(b ?? '0')}`
    else if (fn === 'translateX' && !out.translate) out.translate = `${PX(a)} 0px`
    else if (fn === 'translateY') out.translate = `${out.translate?.split(' ')[0] ?? '0px'} ${PX(a)}`
    else if (fn === 'scale') out.scale = b && b !== a ? `${a} ${b}` : a
    else if (fn === 'scaleX') out.scale = `${a} 1`
    else if (fn === 'scaleY') out.scale = `1 ${a}`
    else if (fn === 'rotate' || fn === 'rotateZ') out.rotate = DEG(a)
    else return null
  }
  return rest.trim() ? null : out
}

const REST: Record<string, string> = {
  opacity: '1',
  translate: '0px 0px',
  scale: '1',
  rotate: '0deg',
  filter: 'blur(0px)',
}
/** What a property is before anything moves it: the layer's own value, or none of it. */
export const restOf = (prop: string, own?: string) => own ?? REST[prop] ?? ''

/** Transforms as independent properties, when every step allows it. */
export function independent(steps: Step[]): Step[] {
  const parts = steps.map((s) => {
    const t = s.decls.find(([k]) => k === 'transform')?.[1]
    return t === undefined ? undefined : split(t)
  })
  if (parts.includes(null)) return steps
  const used = ['translate', 'rotate', 'scale'].filter((p) => parts.some((x) => x?.[p]))
  return steps.map((s, i) => {
    const t = parts[i]
    if (!t) return s
    return {
      at: s.at,
      decls: [
        ...s.decls.filter(([k]) => k !== 'transform'),
        ...used.map((p): [string, string] => [p, t[p] ?? restOf(p)]),
      ],
    }
  })
}

export function tracksOf(steps: Step[]): { prop: string; keys: Key[] }[] {
  const by = new Map<string, Key[]>()
  for (const s of steps)
    for (const [k, value] of s.decls) if (k !== EASE) by.set(k, [...(by.get(k) ?? []), { at: s.at, value }])
  return [...by].map(([prop, keys]) => ({ prop, keys }))
}

const NUM = /-?\d*\.?\d+/g

/** The value between keys, as a straight line; what is not made of numbers holds until the next. */
export function valueAt(keys: Key[], at: number, rest: string): string {
  const after = keys.find((k) => k.at >= at - 0.01)
  const before = keys.findLast((k) => k.at <= at + 0.01)
  if (before && after && near(before.at, after.at)) return before.value
  const a = before ?? { at: 0, value: rest }
  const b = after ?? { at: 100, value: rest }
  const k = b.at === a.at ? 0 : (at - a.at) / (b.at - a.at)
  if (a.value.replace(NUM, '#') !== b.value.replace(NUM, '#')) return a.value || b.value
  const to = b.value.match(NUM) ?? []
  let i = 0
  return a.value.replace(NUM, (n) => String(round(Number(n) + (Number(to[i++]) - Number(n)) * k)))
}

export function setKey(steps: Step[], prop: string, at: number, value: string): Step[] {
  const has = steps.some((s) => near(s.at, at))
  const all = has ? steps : [...steps, { at: round(at), decls: [] }].sort((a, b) => a.at - b.at)
  return all.map((s) =>
    near(s.at, at)
      ? {
          ...s,
          decls: s.decls.some(([k]) => k === prop)
            ? s.decls.map((d): [string, string] => (d[0] === prop ? [prop, value] : d))
            : [...s.decls, [prop, value]],
        }
      : s,
  )
}

export function dropKey(steps: Step[], prop: string, at: number): Step[] {
  return steps
    .map((s) => (near(s.at, at) ? { ...s, decls: s.decls.filter(([k]) => k !== prop) } : s))
    .filter((s) => s.decls.some(([k]) => k !== EASE))
}

export function moveKey(steps: Step[], prop: string, from: number, to: number): Step[] {
  const s = steps.find((x) => near(x.at, from))
  const value = s?.decls.find(([k]) => k === prop)?.[1]
  if (!s || value === undefined || near(from, to)) return steps
  // The way out of a key goes with it when nothing else is on that moment.
  const ease = s.decls.find(([k]) => k === EASE)?.[1]
  const alone = s.decls.every(([k]) => k === prop || k === EASE)
  let next = setKey(dropKey(steps, prop, from), prop, to, value)
  if (ease && alone) next = setKey(next, EASE, to, ease)
  return next
}

/** The same moments in a longer or shorter duration. Keys past the end land on it. */
export const stretch = (steps: Step[], from: number, to: number): Step[] =>
  steps.map((s) => ({ ...s, at: round(Math.min(100, (s.at * from) / Math.max(1, to))) }))

const trim = (n: number) => String(round(n))
/** A value as people write it: `40%`, `0, 12`, `94%`, `8°`, `4`. */
export function shown(prop: string, v: string): string {
  const nums = v.match(NUM)?.map(Number) ?? []
  if (prop === 'opacity' && /^[\d.]+$/.test(v)) return `${trim(Number(v) * 100)}%`
  if (prop === 'translate' && /^-?[\d.]+px( -?[\d.]+px)?$/.test(v))
    return `${trim(nums[0] ?? 0)}, ${trim(nums[1] ?? 0)}`
  if (prop === 'scale' && /^[\d. -]+$/.test(v)) return nums.map((n) => `${trim(n * 100)}%`).join(', ')
  if (prop === 'rotate' && /^-?[\d.]+deg$/.test(v)) return `${trim(nums[0] ?? 0)}°`
  if (prop === 'filter' && /^blur\([\d.]+px\)$/.test(v)) return trim(nums[0] ?? 0)
  return v
}
/** The other way; null when it cannot be read as this property. */
export function typed(prop: string, text: string): string | null {
  const t = text.trim()
  if (!t) return null
  const nums = t.match(NUM)?.map(Number) ?? []
  const plain = /^[-\d.,%°\s]+(px|deg)?$/.test(t)
  if (!plain) return t
  const n = nums[0]
  if (n === undefined) return null
  if (prop === 'opacity') return trim(Math.min(1, Math.max(0, t.includes('%') || n > 1 ? n / 100 : n)))
  if (prop === 'translate') return t.includes('%') ? t.replace(/,\s*/, ' ') : `${n}px ${nums[1] ?? 0}px`
  if (prop === 'scale') {
    const f = (x: number) => trim(t.includes('%') || x > 10 ? x / 100 : x)
    return nums[1] === undefined ? f(n) : `${f(n)} ${f(nums[1])}`
  }
  if (prop === 'rotate') return `${n}deg`
  if (prop === 'filter') return `blur(${Math.max(0, n)}px)`
  return t
}
