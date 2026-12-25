// SPDX-License-Identifier: AGPL-3.0-only
/** The microphone in the composer (D-270): press, talk and click layers, press again. */

import { listen } from '@tauri-apps/api/event'
import { useEffect, useState } from 'react'
import { commands } from '../bindings'
import { useDoc } from '../doc/store'
import { I } from '../ui/icons'
import { Button, cx, Tip } from '../ui/kit'
import { speechModel, startTalking, stopTalking, useTalk } from './talk'

const oops = (e: unknown) => useDoc.getState().say(String(e instanceof Error ? e.message : e), 'error')

export function TalkButton({ onText }: { onText: (text: string) => void }) {
  const state = useTalk((s) => s.state)
  const [offer, setOffer] = useState<{ mb: number; pct: number | null } | null>(null)
  const start = async () => {
    try {
      const m = await speechModel()
      if (m.ready) return await startTalking()
      setOffer({ mb: m.mb, pct: m.busy ? 0 : null })
    } catch (e) {
      oops(e)
    }
  }
  const stop = async (keep: boolean) => {
    try {
      const text = await stopTalking(keep)
      if (text) onText(text)
      else if (keep) useDoc.getState().say('Nothing was heard. Check the microphone and try again.')
    } catch (e) {
      oops(e)
    }
  }
  const press = () => (state === 'recording' ? void stop(true) : void start())
  // biome-ignore lint/correctness/useExhaustiveDependencies: the listeners follow the state only
  useEffect(() => {
    const limit = () => void stop(true)
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey && e.code === 'Space') {
        e.preventDefault()
        if (state !== 'hearing') press()
      } else if (e.key === 'Escape' && state === 'recording') {
        e.preventDefault()
        e.stopPropagation()
        void stop(false)
      }
    }
    window.addEventListener('beryl:talk-limit', limit)
    window.addEventListener('keydown', key, true)
    return () => {
      window.removeEventListener('beryl:talk-limit', limit)
      window.removeEventListener('keydown', key, true)
    }
  }, [state])
  const fetchModel = async () => {
    setOffer((o) => o && { ...o, pct: 0 })
    const off = await listen<number>('speech-model', (e) => setOffer((o) => o && { ...o, pct: e.payload }))
    try {
      await commands.speechFetch()
      setOffer(null)
      await startTalking()
    } catch (e) {
      setOffer((o) => o && { ...o, pct: null })
      oops(e)
    }
    off()
  }
  return (
    <>
      <Tip label={state === 'recording' ? 'Done' : 'Talk and click layers'} keys="Ctrl Shift Space" side="top">
        <button
          type="button"
          aria-label={state === 'recording' ? 'Stop recording' : 'Talk while you point'}
          aria-pressed={state === 'recording'}
          disabled={state === 'hearing'}
          onClick={press}
          className={cx(
            'flex size-7 shrink-0 items-center justify-center rounded-control transition-colors motion hover:bg-[var(--hover)] hover:text-ink',
            state === 'recording' ? 'bg-accent-subtle text-ink' : 'text-ink-3',
          )}
        >
          {state === 'recording' ? (
            <span className="size-2.5 rounded-[2px] bg-current" aria-hidden />
          ) : (
            <I.mic size={15} />
          )}
        </button>
      </Tip>
      {offer && (
        <div
          role="dialog"
          aria-label="Get the speech model"
          className="pop glass-pop absolute right-2 bottom-full left-2 z-40 mb-2 p-3 text-[12px] leading-[17px] text-ink-2"
        >
          <p>
            Talk and click layers instead of typing. This needs a speech model, {offer.mb} MB, once. It runs on this
            computer and your voice stays here.
          </p>
          {offer.pct === null ? (
            <div className="mt-2.5 flex justify-end gap-1.5">
              <Button size="sm" variant="ghost" onClick={() => setOffer(null)}>
                Not now
              </Button>
              <Button size="sm" variant="secondary" onClick={() => void fetchModel()}>
                Download
              </Button>
            </div>
          ) : (
            <div
              role="progressbar"
              aria-label="Downloading"
              aria-valuenow={offer.pct}
              className="mt-3 mb-1 h-1 overflow-hidden rounded-full bg-[var(--hover)]"
            >
              <div
                className="h-full origin-left bg-ink transition-transform motion"
                style={{ transform: `scaleX(${offer.pct / 100})` }}
              />
            </div>
          )}
        </div>
      )}
    </>
  )
}

/** Over the composer while it records: the time, what was pointed at, and how to leave. */
export function TalkLine() {
  const { state, since, pointed } = useTalk()
  const [, tick] = useState(0)
  useEffect(() => {
    if (state !== 'recording') return
    const t = setInterval(() => tick((n) => n + 1), 1000)
    return () => clearInterval(t)
  }, [state])
  if (state === 'off') return null
  const s = Math.max(0, Math.floor((Date.now() - since) / 1000))
  return (
    <p role="status" className="flex items-center gap-2 px-3.5 pt-2.5 text-[11.5px] text-ink-2">
      <span aria-hidden className={cx('size-1.5 rounded-full bg-ink', state === 'recording' && 'talk-dot')} />
      {state === 'hearing' ? (
        'Writing down what you said…'
      ) : (
        <>
          <span className="tabular-nums">{`${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`}</span>
          <span className="min-w-0 flex-1 truncate text-ink-3">
            {pointed ? `${pointed} ${pointed === 1 ? 'layer' : 'layers'} pointed at` : 'Click layers as you talk'}
          </span>
          <span className="text-ink-3">Esc to cancel</span>
        </>
      )}
    </p>
  )
}
