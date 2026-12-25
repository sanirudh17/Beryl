// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it, vi } from 'vitest'
import {
  compareVersions,
  EVERY_MS,
  knownUpdate,
  onUpdateReport,
  RETRY_MS,
  rememberUpdate,
  reportUpdate,
  STALE_MS,
  shouldNotify,
  watchUpdates,
} from './updateNotify'

describe('update popup rule', () => {
  it('compares versions by number, ignoring v and suffixes', () => {
    expect(compareVersions('v0.10.0', '0.9.9')).toBe(1)
    expect(compareVersions('0.1', '0.1.0')).toBe(0)
    expect(compareVersions('0.2.0-rc.1', '0.2.0')).toBe(0)
    expect(compareVersions('0.1.0', '0.1.1')).toBe(-1)
  })
  it('shows a newer release once, until a later one', () => {
    expect(shouldNotify('0.2.0', '0.1.0', null)).toBe(true)
    expect(shouldNotify('0.2.0', '0.1.0', '0.2.0')).toBe(false)
    expect(shouldNotify('0.3.0', '0.1.0', '0.2.0')).toBe(true)
    expect(shouldNotify('0.1.0', '0.1.0', null)).toBe(false)
    expect(shouldNotify('0.0.9', '0.1.0', null)).toBe(false)
  })
})

describe('update watcher (D-240)', () => {
  // A hand-driven clock: timers fire only when the test advances time.
  function fakeClock() {
    let t = 1_000_000
    let seq = 0
    const timers = new Map<number, { at: number; f: () => void }>()
    return {
      now: () => t,
      setTimeout: (f: () => void, ms: number) => {
        timers.set(++seq, { at: t + ms, f })
        return seq
      },
      clearTimeout: (id: unknown) => void timers.delete(id as number),
      async advance(ms: number) {
        const end = t + ms
        for (;;) {
          const next = [...timers.entries()].sort((a, b) => a[1].at - b[1].at)[0]
          if (!next || next[1].at > end) break
          timers.delete(next[0])
          t = next[1].at
          next[1].f()
          for (let i = 0; i < 5; i++) await Promise.resolve()
        }
        t = end
      },
    }
  }

  it('checks at launch and finds a release', async () => {
    const clock = fakeClock()
    const found = vi.fn()
    watchUpdates(async () => ({ current: '0.3.2', available: '0.4.0' }), found, clock)
    await clock.advance(0)
    expect(found).toHaveBeenCalledWith({ current: '0.3.2', available: '0.4.0' })
  })

  it('finds a release published while Beryl is open', async () => {
    const clock = fakeClock()
    const found = vi.fn()
    let available: string | null = null
    watchUpdates(async () => ({ current: '0.3.2', available }), found, clock)
    await clock.advance(0)
    expect(found).toHaveBeenLastCalledWith({ current: '0.3.2', available: null })
    available = '0.4.0'
    await clock.advance(EVERY_MS)
    expect(found).toHaveBeenLastCalledWith({ current: '0.3.2', available: '0.4.0' })
  })

  it('tries again seconds after a failed check', async () => {
    const clock = fakeClock()
    const found = vi.fn()
    let calls = 0
    watchUpdates(
      async () => {
        if (++calls === 1) throw new Error('offline')
        return { current: '0.3.2', available: '0.4.0' }
      },
      found,
      clock,
    )
    await clock.advance(0)
    expect(found).not.toHaveBeenCalled()
    await clock.advance(RETRY_MS[0])
    expect(calls).toBe(2)
    expect(found).toHaveBeenCalledOnce()
  })

  it('checks again when the window comes back after a while, not right away', async () => {
    const clock = fakeClock()
    const check = vi.fn(async () => ({ current: '0.3.2', available: null }))
    const w = watchUpdates(check, () => {}, clock)
    await clock.advance(0)
    w.wake()
    await clock.advance(0)
    expect(check).toHaveBeenCalledTimes(1)
    await clock.advance(STALE_MS)
    w.wake()
    await clock.advance(0)
    expect(check).toHaveBeenCalledTimes(2)
  })

  it('a window that comes back after a failed check looks at once', async () => {
    const clock = fakeClock()
    const check = vi.fn(async () => {
      throw new Error('offline')
    })
    const w = watchUpdates(check, () => {}, clock)
    await clock.advance(0)
    w.wake()
    await clock.advance(0)
    expect(check).toHaveBeenCalledTimes(2)
  })

  it('remembers a release for the next launch until it is installed or gone', () => {
    const kept = new Map<string, string>()
    const store = {
      getItem: (k: string) => kept.get(k) ?? null,
      setItem: (k: string, v: string) => void kept.set(k, v),
      removeItem: (k: string) => void kept.delete(k),
    }
    rememberUpdate({ current: '0.4.0', available: '0.4.1' }, store)
    expect(knownUpdate('0.4.0', store)).toEqual({ current: '0.4.0', available: '0.4.1' })
    expect(knownUpdate('0.4.1', store)).toBeNull()
    rememberUpdate({ current: '0.4.0', available: null }, store)
    expect(knownUpdate('0.4.0', store)).toBeNull()
  })

  it('stops', async () => {
    const clock = fakeClock()
    const check = vi.fn(async () => ({ current: '0.3.2', available: '0.4.0' }))
    const w = watchUpdates(check, () => {}, clock)
    w.stop()
    await clock.advance(EVERY_MS * 3)
    expect(check).not.toHaveBeenCalled()
  })

  it('About reports to the popup', () => {
    const heard = vi.fn()
    const off = onUpdateReport(heard)
    reportUpdate({ current: '0.3.2', available: '0.4.0' })
    off()
    reportUpdate({ current: '0.3.2', available: '0.4.1' })
    expect(heard).toHaveBeenCalledOnce()
  })
})
