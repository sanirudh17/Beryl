// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The prototype player (D-162): frames play full-window with their motion running. A layer with a
 * `go` link takes a click to its frame (or back), with its transition and duration; Escape or the
 * close button ends. Frames are static documents with no script: the player reads clicks from
 * outside (same-origin srcdoc), so nothing in a design can run code.
 */

import { useEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import { frameDocument } from '../canvas/render'
import { useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { I } from '../ui/icons'
import { IconButton } from '../ui/kit'

interface PlayerState {
  frame: string | null
  history: string[]
  play: (frame: string) => void
  close: () => void
}

export const usePlayer = create<PlayerState>((set) => ({
  frame: null,
  history: [],
  play: (frame) => set({ frame, history: [] }),
  close: () => set({ frame: null, history: [] }),
}))

/** The first frame on the page, by position (top to bottom, left to right). */
export function firstFrame(): string | null {
  const { nodes, children } = useDoc.getState()
  const frames = (children.get('') ?? [])
    .map((id) => nodes.get(id))
    .filter((n) => n?.kind === 'frame' && !n.hidden)
    .sort((a, b) => (a?.frame?.y ?? 0) - (b?.frame?.y ?? 0) || (a?.frame?.x ?? 0) - (b?.frame?.x ?? 0))
  return frames[0]?.id ?? null
}

type Shown = { id: string; html: string; w: number; h: number; key: number }

const KEYFRAMES: Record<string, (enter: boolean) => Keyframe[]> = {
  dissolve: (e) => (e ? [{ opacity: 0 }, { opacity: 1 }] : [{ opacity: 1 }, { opacity: 0 }]),
  'slide-left': (e) => (e ? [{ transform: 'translateX(100%)' }, { transform: 'none' }] : []),
  'slide-right': (e) => (e ? [{ transform: 'translateX(-100%)' }, { transform: 'none' }] : []),
  'slide-up': (e) => (e ? [{ transform: 'translateY(100%)' }, { transform: 'none' }] : []),
  'slide-down': (e) => (e ? [{ transform: 'translateY(-100%)' }, { transform: 'none' }] : []),
  'push-left': (e) =>
    e
      ? [{ transform: 'translateX(100%)' }, { transform: 'none' }]
      : [{ transform: 'none' }, { transform: 'translateX(-100%)' }],
  'push-right': (e) =>
    e
      ? [{ transform: 'translateX(-100%)' }, { transform: 'none' }]
      : [{ transform: 'none' }, { transform: 'translateX(100%)' }],
}

export function Player() {
  const frame = usePlayer((s) => s.frame)
  const [shown, setShown] = useState<Shown[]>([])
  const stage = useRef<HTMLDivElement>(null)
  const counter = useRef(0)
  const anim = useRef<{ kind: string; ms: number } | null>(null)
  // The player stays invisible over the canvas until its first frame has drawn, then fades in:
  // never a black screen while the frame is built (D-203). A slow frame shows after 1.2 s anyway.
  const [ready, setReady] = useState(false)
  const open = !!frame
  useEffect(() => {
    if (!open) {
      setReady(false)
      return
    }
    const t = setTimeout(() => setReady(true), 1200)
    return () => clearTimeout(t)
  }, [open])

  // Load the frame being played; animate it in over the previous one.
  useEffect(() => {
    if (!frame) {
      setShown([])
      return
    }
    let gone = false
    void frameDocument(frame, { still: false, meta: true }).then((d) => {
      if (gone) return
      const key = ++counter.current
      setShown((prev) => [...prev.slice(-1), { id: frame, ...d, key }])
    })
    return () => {
      gone = true
    }
  }, [frame])

  useEffect(() => {
    if (!frame) return
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') usePlayer.getState().close()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [frame])

  if (!frame) return null
  const name = layerName(useDoc.getState().nodes.get(frame) ?? ({ name: 'Frame' } as never))

  const go = (to: string, kind: string, ms: number) => {
    const s = usePlayer.getState()
    anim.current = { kind, ms }
    if (to === 'back') {
      const prev = s.history[s.history.length - 1]
      if (prev) usePlayer.setState({ frame: prev, history: s.history.slice(0, -1) })
    } else if (useDoc.getState().nodes.get(to))
      usePlayer.setState({ frame: to, history: [...s.history, s.frame as string] })
  }

  const wire = (iframe: HTMLIFrameElement) => {
    const doc = iframe.contentDocument
    if (!doc) return
    const style = doc.createElement('style')
    style.textContent = '[data-b-go]{cursor:pointer}'
    doc.head.appendChild(style)
    // Focus may sit in the played frame after a click: Escape closes from there too.
    doc.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') usePlayer.getState().close()
    })
    doc.addEventListener(
      'click',
      (e) => {
        e.preventDefault()
        const el = (e.target as Element | null)?.closest('[data-b-go]')
        if (!el) return
        const to = el.getAttribute('data-b-go') ?? ''
        go(to, el.getAttribute('data-b-go-anim') ?? 'instant', Number(el.getAttribute('data-b-go-ms') ?? 300))
      },
      true,
    )
  }

  return (
    <div
      role="dialog"
      aria-label="Prototype"
      aria-busy={!ready || undefined}
      data-player
      data-ready={ready || undefined}
      className="player fixed inset-0 z-[80] flex flex-col bg-[#0b0b0c]"
    >
      <div className="flex h-11 shrink-0 items-center gap-2 px-3 text-[12.5px] text-white/70">
        <I.play size={14} />
        <span className="min-w-0 flex-1 truncate">{name}</span>
        <span className="text-white/40">Esc to close</span>
        <IconButton
          icon={I.close}
          label="Close prototype"
          className="text-white/80"
          onClick={() => usePlayer.getState().close()}
        />
      </div>
      <div ref={stage} className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden">
        {shown.map((s, i) => {
          const top = i === shown.length - 1
          const scale = Math.min(
            1,
            ((stage.current?.clientWidth ?? 1200) - 48) / s.w,
            ((stage.current?.clientHeight ?? 800) - 48) / s.h,
          )
          return (
            <iframe
              key={s.key}
              title={top ? 'Current frame' : 'Previous frame'}
              sandbox="allow-same-origin"
              srcDoc={s.html}
              data-frame={s.id}
              className="absolute drop-shadow-[0_20px_50px_rgb(0_0_0/0.45)]"
              style={{
                width: s.w,
                height: s.h,
                transform: `scale(${scale})`,
                zIndex: i,
                border: 0,
                colorScheme: 'light',
              }}
              onLoad={(e) => {
                const el = e.currentTarget
                wire(el)
                // Shown once the frame has painted its first picture.
                requestAnimationFrame(() => setReady(true))
                const a = anim.current
                if (!top || !a || a.kind === 'instant' || !KEYFRAMES[a.kind]) return
                const t = {
                  duration: a.ms,
                  easing: 'cubic-bezier(.22,1,.36,1)',
                  composite: 'add' as CompositeOperation,
                }
                el.animate(KEYFRAMES[a.kind]?.(true) ?? [], t)
                const prev = el.previousElementSibling as HTMLElement | null
                const out = KEYFRAMES[a.kind]?.(false) ?? []
                if (prev && out.length) prev.animate(out, { ...t, fill: 'forwards' })
              }}
            />
          )
        })}
      </div>
    </div>
  )
}
