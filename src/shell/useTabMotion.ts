// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Tab open and close motion, after monocode's `useTabCloseMotion` and `TabWidthMotion`
 * (hardbeat920/monocode, MIT; see NOTICE). A tab never animates itself: its *slot* does. A new
 * tab's slot grows from nothing to the tab's own width; a closed tab stays where it was as an
 * inert ghost while its slot shrinks to nothing, so its neighbours close the gap. The tab inside
 * keeps its size the whole time and is clipped, never squeezed, so its label never reflows.
 */
import { useCallback, useLayoutEffect, useRef, useState } from 'react'

/** Matches `--tab-motion` in base.css. */
export const TAB_MOTION_MS = 200

export type TabMotionEntry<T extends { id: string }> = {
  id: string
  item: T
  opening: boolean
  closing: boolean
  /** A closing tab's last width, so its slot starts exactly there. */
  width: number
}

const reduced = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches

const idle = <T extends { id: string }>(item: T): TabMotionEntry<T> => ({
  id: item.id,
  item,
  opening: false,
  closing: false,
  width: 0,
})

/** The live order with each closing tab put back after the tab it followed. Exported for tests. */
export function withGhosts(oldOrder: readonly string[], live: readonly string[], ghosts: ReadonlySet<string>) {
  const order = [...live]
  for (const id of oldOrder) {
    if (!ghosts.has(id) || order.includes(id)) continue
    let at = 0
    for (let i = oldOrder.indexOf(id) - 1; i >= 0; i--) {
      const prev = order.indexOf(oldOrder[i] as string)
      if (prev >= 0) {
        at = prev + 1
        break
      }
    }
    order.splice(at, 0, id)
  }
  return order
}

export function useTabMotion<T extends { id: string }>(items: readonly T[]) {
  const widths = useRef(new Map<string, number>())
  const observers = useRef(new Map<string, ResizeObserver>())
  const refs = useRef(new Map<string, (node: HTMLElement | null) => void>())
  const key = items.map((t) => t.id).join('\0')
  const [tracked, setTracked] = useState(key)
  // The first render shows what is there: a restored session just appears.
  const [entries, setEntries] = useState(() => items.map(idle))
  let shown = entries

  if (key !== tracked) {
    const nextIds = items.map((t) => t.id)
    const next = new Map(items.map((t) => [t.id, t]))
    const nextSet = new Set(nextIds)
    const live = entries.filter((e) => !e.closing)
    const prevIds = live.map((e) => e.id)
    // Every tab replaced at once (another window's set, a reset): no motion, as in monocode.
    const replaced = prevIds.length > 0 && nextIds.length > 0 && prevIds.every((id) => !nextSet.has(id))
    if (replaced || reduced()) {
      shown = items.map(idle)
    } else {
      const ghosts = entries.filter((e) => e.closing && !nextSet.has(e.id))
      for (const e of live) {
        if (nextSet.has(e.id)) continue
        ghosts.push({ ...e, closing: true, opening: false, width: widths.current.get(e.id) ?? 0 })
      }
      const ghostById = new Map(ghosts.map((e) => [e.id, e]))
      const liveById = new Map(live.map((e) => [e.id, e]))
      const order = withGhosts(
        entries.map((e) => e.id),
        nextIds,
        new Set(ghostById.keys()),
      )
      shown = order.flatMap((id) => {
        const item = next.get(id)
        if (!item) {
          const g = ghostById.get(id)
          return g ? [g] : []
        }
        const before = liveById.get(id)
        return [{ id, item, closing: false, opening: before ? before.opening : prevIds.length > 0, width: 0 }]
      })
    }
    setTracked(key)
    setEntries(shown)
  }

  /** A ref for a live tab: its width is kept, so a close starts from it. */
  const measure = useCallback((id: string) => {
    let cb = refs.current.get(id)
    if (!cb) {
      cb = (node: HTMLElement | null) => {
        observers.current.get(id)?.disconnect()
        observers.current.delete(id)
        if (!node || typeof ResizeObserver === 'undefined') return
        const ro = new ResizeObserver(([e]) => {
          const w = e?.borderBoxSize?.[0]?.inlineSize ?? e?.contentRect.width ?? 0
          if (w > 1) widths.current.set(id, w)
        })
        ro.observe(node)
        observers.current.set(id, ro)
      }
      refs.current.set(id, cb)
    }
    return cb
  }, [])

  useLayoutEffect(() => {
    const kept = new Set(entries.map((e) => e.id))
    for (const id of refs.current.keys()) {
      if (!kept.has(id)) {
        refs.current.delete(id)
        widths.current.delete(id)
      }
    }
  }, [entries])

  useLayoutEffect(
    () => () => {
      for (const ro of observers.current.values()) ro.disconnect()
    },
    [],
  )

  const finish = useCallback((id: string) => {
    setEntries((cur) => {
      const e = cur.find((c) => c.id === id)
      if (e?.closing) {
        widths.current.delete(id)
        refs.current.delete(id)
        return cur.filter((c) => c.id !== id)
      }
      return cur.map((c) => (c.id === id ? { ...c, opening: false } : c))
    })
  }, [])

  const current = new Map(items.map((t) => [t.id, t]))
  const displayed = shown.map((e) => ({ ...e, item: current.get(e.id) ?? e.item }))
  const moving = displayed.some((e) => e.opening || e.closing)
  return { displayed, measure, finish, moving }
}

/**
 * Runs one slot's motion: an opening slot measures the tab inside it and grows to that width;
 * a closing slot shrinks from its last width. Two frames first, so the start is painted.
 */
export function useSlotMotion(
  phase: 'opening' | 'closing' | null,
  slot: React.RefObject<HTMLDivElement | null>,
  onFinish: () => void,
) {
  const done = useRef(onFinish)
  done.current = onFinish
  useLayoutEffect(() => {
    const el = slot.current
    if (!phase || !el) return
    if (reduced()) {
      done.current()
      return
    }
    if (phase === 'opening') {
      const tab = el.firstElementChild as HTMLElement | null
      el.style.setProperty('--tab-slot-w', `${tab?.offsetWidth ?? 0}px`)
    }
    let inner = 0
    let timer = 0
    const outer = requestAnimationFrame(() => {
      inner = requestAnimationFrame(() => {
        el.toggleAttribute('data-collapsed', phase === 'closing')
        timer = window.setTimeout(() => done.current(), TAB_MOTION_MS)
      })
    })
    return () => {
      cancelAnimationFrame(outer)
      cancelAnimationFrame(inner)
      window.clearTimeout(timer)
    }
  }, [phase, slot])
}
