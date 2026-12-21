// SPDX-License-Identifier: AGPL-3.0-only
/**
 * "An update is available", once per release (after Glint). Beryl asks GitHub Releases quietly a
 * few seconds after launch, every two hours after that, and when the window comes back after a
 * while (D-240); the card appears only for a newer version the user has not dismissed. Dismissing
 * remembers that version, so it stays away until the next release. A release Settings › About finds
 * shows the card too. A failed check says nothing and is tried again in a minute. The card wears
 * the window's material.
 *
 * Both versions are real: "You're on" is the running app's own version (package.json, through
 * Tauri's package info) and the new one is the version in the signed release feed.
 */

import { useEffect, useState } from 'react'
import { commands } from '../bindings'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, IconButton } from '../ui/kit'
import { DISMISS_KEY, onUpdateReport, shouldNotify, type UpdateFound, watchUpdates } from './updateNotify'

export type UpdateState =
  | { kind: 'hidden' }
  | { kind: 'available'; current: string; latest: string }
  | { kind: 'installing'; latest: string }
  | { kind: 'error'; latest: string; text: string }

export function UpdatePopup() {
  const [state, setState] = useState<UpdateState>({ kind: 'hidden' })

  useEffect(() => {
    // The browser preview can show the card for review: ?update=0.2.0
    const preview = new URLSearchParams(location.search).get('update')
    if (!inTauri) {
      if (preview)
        setState({ kind: 'available', current: String(import.meta.env.VITE_APP_VERSION ?? ''), latest: preview })
      return
    }
    // It sits in the bottom-right corner above the zoom, as wide as its one-line message.
    // The first check waits for the launch to settle; then Beryl keeps looking (watchUpdates).
    const show = (r: UpdateFound) => {
      if (!r.available) return
      let dismissed: string | null = null
      try {
        dismissed = localStorage.getItem(DISMISS_KEY)
      } catch {}
      if (!shouldNotify(r.available, r.current, dismissed)) return
      const latest = r.available
      // Never interrupt an install, an error the user is reading, or the same card.
      setState((s) => (s.kind === 'hidden' ? { kind: 'available', current: r.current, latest } : s))
    }
    const watch = watchUpdates(() => commands.updateCheck(), show)
    const wake = () => {
      if (document.visibilityState === 'visible') watch.wake()
    }
    window.addEventListener('focus', wake)
    document.addEventListener('visibilitychange', wake)
    const off = onUpdateReport(show)
    return () => {
      watch.stop()
      off()
      window.removeEventListener('focus', wake)
      document.removeEventListener('visibilitychange', wake)
    }
  }, [])

  if (state.kind === 'hidden') return null

  const dismiss = () => {
    try {
      localStorage.setItem(DISMISS_KEY, state.latest)
    } catch {}
    setState({ kind: 'hidden' })
  }
  const install = async () => {
    setState({ kind: 'installing', latest: state.latest })
    try {
      await commands.updateInstall()
    } catch (e) {
      setState({ kind: 'error', latest: state.latest, text: String(e) })
    }
  }

  return (
    <div
      role="dialog"
      aria-label="Update available"
      data-state="open"
      data-update-popup
      className="update-popup pop glass-pop fixed right-[14px] bottom-[72px] z-[60] w-max max-w-[calc(100vw-28px)] rounded-dialog p-4 text-ink"
    >
      <div className="flex items-center gap-2.5">
        <span className="flex size-7 shrink-0 items-center justify-center rounded-control bg-[color-mix(in_oklab,var(--accent)_16%,transparent)] text-accent">
          <I.export size={15} />
        </span>
        <span className="min-w-0 flex-1 text-[13px] font-medium">Update available</span>
        {state.kind !== 'installing' && (
          <IconButton icon={I.close} label="Dismiss" iconSize={14} className="-mr-1 size-7!" onClick={dismiss} />
        )}
      </div>
      {state.kind === 'available' && (
        <>
          <p className="mt-2 whitespace-nowrap text-[12.5px] leading-[19px] text-ink-2">
            Beryl <span className="font-medium text-ink">{state.latest}</span> is ready to install. You're on{' '}
            {state.current}.
          </p>
          <div className="mt-3.5 flex items-center gap-2">
            <Button variant="ink" size="sm" onClick={() => void install()}>
              Update now
            </Button>
            <Button variant="ghost" size="sm" onClick={dismiss}>
              Later
            </Button>
          </div>
        </>
      )}
      {state.kind === 'installing' && (
        <>
          <p className="mt-2 text-[12.5px] leading-[19px] text-ink-2" aria-live="polite">
            Downloading Beryl <span className="font-medium text-ink">{state.latest}</span>. Beryl closes to install it,
            then opens again.
          </p>
          <div className="update-progress mt-3" aria-hidden>
            <span />
          </div>
        </>
      )}
      {state.kind === 'error' && (
        <>
          <p role="alert" className="mt-2 text-[12.5px] leading-[19px] text-ink-2">
            {state.text}
          </p>
          <div className="mt-3.5 flex items-center gap-2">
            <Button variant="secondary" size="sm" onClick={() => void install()}>
              Try again
            </Button>
            <Button variant="ghost" size="sm" onClick={dismiss}>
              Close
            </Button>
          </div>
        </>
      )}
    </div>
  )
}
