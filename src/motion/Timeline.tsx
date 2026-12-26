// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The timeline (D-272): the motion of one frame along its time. Every animated layer has a bar;
 * the selected one opens into its properties, each with its keyframes. The playhead shows the
 * frame at that moment, and a value typed there becomes a keyframe. What it writes is ordinary
 * CSS: a project motion and the layer's `animation`.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import {
  type KeyboardEvent,
  type PointerEvent as RPointer,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { create } from 'zustand'
import { commands } from '../bindings'
import { sendToFrame } from '../canvas/FrameView'
import { useSel } from '../canvas/selection'
import { type Animation, animationValue, parseAnimation } from '../design/motion'
import { useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { layerName, type NodeData } from '../doc/types'
import { I } from '../ui/icons'
import { cx, IconButton, Tip } from '../ui/kit'
import {
  dropKey,
  EASE,
  independent,
  moveKey,
  parseSteps,
  restOf,
  type Step,
  setKey,
  shown,
  stepsCss,
  stretch,
  tracksOf,
  typed,
  valueAt,
} from './keyframes'

export const useTimeline = create<{ open: boolean }>(() => ({ open: false }))
export const toggleTimeline = () => useTimeline.setState((s) => ({ open: !s.open }))

const PROPS: { prop: string; label: string }[] = [
  { prop: 'opacity', label: 'Opacity' },
  { prop: 'translate', label: 'Move' },
  { prop: 'scale', label: 'Scale' },
  { prop: 'rotate', label: 'Rotate' },
  { prop: 'filter', label: 'Blur' },
  { prop: 'background-color', label: 'Fill' },
  { prop: 'color', label: 'Text colour' },
]
const EASES = [
  { value: '', label: 'Same as the motion' },
  { value: 'linear', label: 'Linear' },
  { value: 'ease-out', label: 'Ease out' },
  { value: 'ease-in', label: 'Ease in' },
  { value: 'ease-in-out', label: 'Ease in and out' },
  { value: 'cubic-bezier(.2,.8,.2,1)', label: 'Snappy' },
  { value: 'cubic-bezier(.34,1.56,.64,1)', label: 'Overshoot' },
  { value: 'step-end', label: 'Hold' },
]
const labelOf = (prop: string) => PROPS.find((p) => p.prop === prop)?.label ?? prop
const NAME_W = 188
const animOf = (n: NodeData) => n.style.find(([k]) => k === 'animation')?.[1]
const oops = (e: unknown) => useDoc.getState().say(String(e), 'error')
const animate = (frame: string, id: string, value: string | null) =>
  useDoc.getState().ops(frame, [{ op: 'set_styles', id, styles: { animation: value } }])
const secs = (ms: number) => `${(ms / 1000).toFixed(2)} s`

interface Row {
  node: NodeData
  a: Animation
  steps: Step[]
  /** Another layer or Beryl owns the motion: an edit makes this layer its own. */
  shared: boolean
}

export function Timeline() {
  const open = useTimeline((s) => s.open)
  const frame = useSel((s) => s.ids[0])
  const root = useDoc((s) => {
    const n = frame ? s.nodes.get(frame) : undefined
    return n ? (n.frame && !n.parent ? n.id : (n.root ?? n.id)) : null
  })
  // It stays with the last frame while nothing is selected.
  const [held, setHeld] = useState<string | null>(null)
  useEffect(() => {
    if (root) setHeld(root)
  }, [root])
  const at = root ?? held
  const there = useDoc((s) => !!at && s.nodes.has(at))
  if (!open) return null
  return at && there ? <Panel key={at} frame={at} /> : <Empty />
}

function Empty() {
  return (
    <section aria-label="Timeline" className="island pointer-events-auto flex h-11 items-center gap-2 px-3 text-[12px]">
      <span className="flex-1 text-ink-3">Select a frame or a layer to see its motion.</span>
      <IconButton icon={I.close} label="Close the timeline" className="size-7" onClick={toggleTimeline} />
    </section>
  )
}

function Panel({ frame }: { frame: string }) {
  const project = useDoc((s) => s.project?.id)
  const nodes = useDoc((s) => s.nodes)
  const system = useSystem(project)
  const sel = useSel((s) => (s.ids.length === 1 ? s.ids[0] : undefined))
  const [time, setTime] = useState(0)
  const [playing, setPlaying] = useState(false)
  const [key, setKeySel] = useState<{ prop: string; at: number } | null>(null)
  /** A drag in progress: this row as it will be. */
  const [draft, setDraft] = useState<Row | null>(null)
  const lane = useRef<HTMLDivElement>(null)
  const undo = useRef<({ name: string; body: string | null } | null)[]>([])
  const redo = useRef<{ name: string; body: string }[]>([])

  const rows = useMemo(() => {
    const names = system.motions.map((m) => m.name)
    const used = new Map<string, number>()
    const mine: [NodeData, Animation][] = []
    for (const n of nodes.values()) {
      const a = parseAnimation(animOf(n), names)
      if (!a) continue
      used.set(a.name, (used.get(a.name) ?? 0) + 1)
      if (n.id === frame || n.root === frame) mine.push([n, a])
    }
    return mine.map(([node, a]): Row => {
      const m = system.motions.find((x) => x.name === a.name)
      return {
        node,
        a,
        steps: independent(parseSteps(m?.keyframes ?? '')),
        shared: !m || m.builtin || (used.get(a.name) ?? 0) > 1,
      }
    })
  }, [nodes, system.motions, frame])
  const list = draft ? rows.map((r) => (r.node.id === draft.node.id ? draft : r)) : rows
  const selected = sel ? nodes.get(sel) : undefined
  const bare =
    selected && selected.id !== frame && selected.root === frame && !rows.some((r) => r.node.id === sel)
      ? selected
      : null
  const last = Math.max(600, ...rows.map((r) => r.a.delay + r.a.duration))
  // Room after the last key, in steps that keep the ruler still during small edits.
  const total = Math.ceil((last * 1.15) / 500) * 500
  const pct = (ms: number) => `${(ms / total) * 100}%`

  // The frame shows the moment under the playhead; after an edit it is asked again, since its
  // animations may have started over.
  // biome-ignore lint/correctness/useExhaustiveDependencies: rows stand for the edits
  useEffect(() => {
    sendToFrame(frame, { t: 'seek', ms: time })
    if (playing) return
    const again = [60, 250].map((d) => setTimeout(() => sendToFrame(frame, { t: 'seek', ms: time }), d))
    return () => again.forEach(clearTimeout)
  }, [frame, time, rows, playing])
  useEffect(() => () => sendToFrame(frame, { t: 'seek', ms: null }), [frame])
  useEffect(() => {
    if (!playing) return
    let raf = 0
    let was = performance.now()
    const tick = (now: number) => {
      const d = now - was
      was = now
      setTime((t) => (t + d >= total ? 0 : t + d))
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [playing, total])

  const save = useCallback(
    async (row: Row, next: { steps?: Step[]; a?: Partial<Animation> }) => {
      if (!project) return
      try {
        const steps = next.steps
        if (steps && !steps.length) {
          undo.current.push(null)
          await animate(frame, row.node.id, null)
          return
        }
        let a = { ...row.a, ...next.a }
        let was: { name: string; body: string | null } | null = null
        if (steps) {
          if (row.shared) {
            const slug = layerName(row.node)
              .toLowerCase()
              .replace(/[^a-z0-9]+/g, '-')
              .replace(/^[^a-z]+|-+$/g, '')
              .slice(0, 32)
            const tail = row.node.id.toLowerCase().replace(/[^a-z0-9]/g, '')
            a = { ...a, name: `${slug || 'motion'}-${tail.slice(-6)}` }
          } else was = { name: a.name, body: system.motions.find((m) => m.name === a.name)?.keyframes ?? null }
          await commands.motionPut(project, a.name, stepsCss(steps), `Motion of ${layerName(row.node)}`)
        }
        const value = animationValue(a)
        const styled = value !== animationValue(row.a) || !animOf(row.node)
        undo.current.push(styled ? null : was)
        redo.current = []
        if (styled) await animate(frame, row.node.id, value)
      } catch (e) {
        oops(e)
      }
    },
    [project, system.motions, frame],
  )

  const start = (n: NodeData, prop: string) => {
    const own = n.style.find(([k]) => k === prop)?.[1]
    const rest = restOf(prop, own) || (prop === 'color' ? 'currentColor' : 'transparent')
    const from: Record<string, string> = {
      opacity: '0',
      translate: '0px 16px',
      scale: '0.94',
      rotate: '-8deg',
      filter: 'blur(8px)',
    }
    const steps: Step[] = [
      { at: 0, decls: [[prop, from[prop] ?? rest]] },
      { at: 100, decls: [[prop, rest]] },
    ]
    void save(
      { node: n, a: { name: '', duration: 500, delay: 0, easing: 'ease-out', repeat: 'once' }, steps, shared: true },
      { steps },
    )
  }
  const addTrack = (row: Row, prop: string) => {
    const own = row.node.style.find(([k]) => k === prop)?.[1]
    const rest = restOf(prop, own) || (prop === 'color' ? 'currentColor' : 'transparent')
    void save(row, { steps: setKey(row.steps, prop, offset(row, time), rest) })
  }
  /** Where the playhead is in a row's own time, 0 to 100. */
  const offset = (row: Row, t: number) =>
    Math.round(Math.min(100, Math.max(0, ((t - row.a.delay) / Math.max(1, row.a.duration)) * 100)) * 100) / 100
  const putKey = (row: Row, prop: string, value: string) => {
    const t = Math.round(time - row.a.delay)
    // Past the end the motion grows to hold it, and the other keys keep their time.
    if (t > row.a.duration + 1)
      return void save(row, {
        steps: setKey(stretch(row.steps, row.a.duration, t), prop, 100, value),
        a: { duration: t },
      })
    void save(row, { steps: setKey(row.steps, prop, offset(row, time), value) })
  }

  /** Drags along the lane: `move` gets how far in ms; the row it returns is written on release. */
  const drag = (
    e: RPointer,
    row: Row,
    move: (ms: number) => { steps?: Step[]; a?: Partial<Animation> },
    tap?: () => void,
  ) => {
    if (e.button !== 0) return
    e.stopPropagation()
    const w = lane.current?.getBoundingClientRect().width ?? 1
    const x0 = e.clientX
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    let next: ReturnType<typeof move> | null = null
    const onMove = (m: PointerEvent) => {
      const px = m.clientX - x0
      if (!next && Math.abs(px) < 3) return
      const raw = (px / w) * total
      next = move(m.altKey ? Math.round(raw) : Math.round(raw / 10) * 10)
      setDraft({ ...row, steps: next.steps ?? row.steps, a: { ...row.a, ...next.a } })
    }
    const done = (keep: boolean) => {
      el.removeEventListener('pointermove', onMove)
      el.removeEventListener('pointerup', up)
      el.removeEventListener('pointercancel', cancel)
      if (next && keep) void save(row, next).finally(() => setDraft(null))
      else setDraft(null)
      if (!next && keep) tap?.()
    }
    const up = () => done(true)
    const cancel = () => done(false)
    el.addEventListener('pointermove', onMove)
    el.addEventListener('pointerup', up)
    el.addEventListener('pointercancel', cancel)
  }

  const scrub = (e: RPointer) => {
    if (e.button !== 0) return
    const r = lane.current?.getBoundingClientRect()
    if (!r) return
    setPlaying(false)
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    const to = (x: number) => setTime(Math.round(Math.min(1, Math.max(0, (x - r.left) / r.width)) * total))
    to(e.clientX)
    const mv = (m: PointerEvent) => to(m.clientX)
    el.addEventListener('pointermove', mv)
    el.addEventListener('pointerup', () => el.removeEventListener('pointermove', mv), { once: true })
    el.addEventListener('pointercancel', () => el.removeEventListener('pointermove', mv), { once: true })
  }

  const active = list.find((r) => r.node.id === sel)
  const keyRow =
    active && key && active.steps.some((s) => Math.abs(s.at - key.at) < 0.02 && s.decls.some(([k]) => k === key.prop))
      ? active
      : null
  const keyEase =
    keyRow?.steps.find((s) => Math.abs(s.at - (key?.at ?? 0)) < 0.02)?.decls.find(([k]) => k === EASE)?.[1] ?? ''
  const nudge = (d: number) => {
    if (!keyRow || !key) return
    const to = Math.min(100, Math.max(0, key.at + (d / keyRow.a.duration) * 100))
    const at = Math.round(to * 100) / 100
    setKeySel({ prop: key.prop, at })
    void save(keyRow, { steps: moveKey(keyRow.steps, key.prop, key.at, at) })
  }

  const onKey = (e: KeyboardEvent) => {
    const k = e.key.toLowerCase()
    const typing = (e.target as HTMLElement).tagName === 'INPUT'
    const eat = () => {
      e.preventDefault()
      e.stopPropagation()
    }
    if (typing) return e.stopPropagation()
    if (e.ctrlKey && project && (k === 'z' || k === 'y')) {
      if (k === 'z' && !e.shiftKey) {
        // Edits to keyframes live in the project, not the page, so the page's undo cannot see them.
        const was = undo.current.pop()
        if (!was?.body) return
        eat()
        const now = system.motions.find((m) => m.name === was.name)?.keyframes
        if (now) redo.current.push({ name: was.name, body: now })
        void commands.motionPut(project, was.name, was.body, null).catch(oops)
      } else {
        const next = redo.current.pop()
        if (!next) return
        eat()
        undo.current.push({
          name: next.name,
          body: system.motions.find((m) => m.name === next.name)?.keyframes ?? null,
        })
        void commands.motionPut(project, next.name, next.body, null).catch(oops)
      }
    } else if (e.key === ' ' && !(e.target as HTMLElement).closest('[role=menu]')) {
      eat()
      setPlaying((p) => !p)
    } else if (keyRow && key && (k === 'delete' || k === 'backspace')) {
      eat()
      setKeySel(null)
      void save(keyRow, { steps: dropKey(keyRow.steps, key.prop, key.at) })
    } else if (keyRow && (k === 'arrowleft' || k === 'arrowright')) {
      eat()
      nudge((k === 'arrowleft' ? -1 : 1) * (e.shiftKey ? 100 : 10))
    } else if (k === 'escape') {
      eat()
      if (key) setKeySel(null)
      else toggleTimeline()
    }
  }

  const step = total <= 1500 ? 250 : total <= 4000 ? 500 : total <= 10000 ? 1000 : Math.ceil(total / 10000) * 1000
  const ticks = Array.from({ length: Math.floor(total / step) + 1 }, (_, i) => i * step)
  return (
    <section
      aria-label="Timeline"
      data-timeline
      tabIndex={-1}
      onKeyDown={onKey}
      onPointerDown={(e) => e.stopPropagation()}
      className="island pointer-events-auto relative flex max-h-[248px] min-h-0 shrink-0 flex-col overflow-hidden text-[12px] outline-none"
    >
      <header className="flex h-10 shrink-0 items-center gap-1 pr-1.5 pl-2">
        <IconButton
          icon={playing ? I.pause : I.play}
          label={playing ? 'Pause' : 'Play'}
          className="size-7"
          onClick={() => setPlaying(!playing)}
        />
        <output className="w-14 text-ink tabular-nums">{secs(time)}</output>
        <span className="min-w-0 flex-1 truncate text-ink-3">{layerName(nodes.get(frame) as NodeData)}</span>
        {keyRow && key && (
          <PickMenu
            label="Easing to the next keyframe"
            text={EASES.find((x) => x.value === keyEase)?.label ?? keyEase}
            options={EASES}
            onPick={(v) =>
              void save(keyRow, {
                steps: v
                  ? setKey(keyRow.steps, EASE, key.at, v)
                  : keyRow.steps.map((s) =>
                      Math.abs(s.at - key.at) < 0.02 ? { ...s, decls: s.decls.filter(([k]) => k !== EASE) } : s,
                    ),
              })
            }
          />
        )}
        <IconButton icon={I.close} label="Close the timeline" className="size-7" onClick={toggleTimeline} />
      </header>
      <div className="relative min-h-0 flex-1 overflow-y-auto pb-1.5">
        <div className="sticky top-0 z-10 flex h-5 bg-[var(--surface)]">
          <div style={{ width: NAME_W }} className="shrink-0" />
          <div
            ref={lane}
            role="slider"
            aria-label="Playhead"
            aria-valuemin={0}
            aria-valuemax={total}
            aria-valuenow={Math.round(time)}
            aria-valuetext={secs(time)}
            tabIndex={0}
            onPointerDown={scrub}
            onKeyDown={(e) => {
              if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
              e.preventDefault()
              e.stopPropagation()
              const d = (e.key === 'ArrowLeft' ? -1 : 1) * (e.shiftKey ? 100 : 10)
              setTime((t) => Math.min(total, Math.max(0, Math.round((t + d) / 10) * 10)))
            }}
            className="relative mr-4 flex-1 cursor-ew-resize touch-none outline-none"
          >
            {ticks.map((t) => (
              <span
                key={t}
                className="absolute top-0.5 -translate-x-1/2 text-[10.5px] text-ink-3 tabular-nums"
                style={{ left: pct(t) }}
              >
                {t / 1000}
              </span>
            ))}
            <span
              aria-hidden
              className="absolute bottom-0 h-2 w-2 -translate-x-1/2 rounded-full bg-ink"
              style={{ left: pct(time) }}
            />
          </div>
        </div>
        {bare && (
          <div className="flex h-8 items-center">
            <Name text={layerName(bare)} on />
            <AddProp label="Animate this layer" text="Animate" taken={[]} onPick={(p) => start(bare, p)} />
          </div>
        )}
        {!list.length && !bare && (
          <p className="px-3 py-2 text-ink-3">Nothing moves in this frame yet. Select a layer to animate it.</p>
        )}
        {list.map((row) => {
          const on = row.node.id === sel
          const { a } = row
          return (
            <div key={row.node.id} data-row={row.node.id}>
              <div className="group/row flex h-8 items-center">
                <Name text={layerName(row.node)} on={on} onClick={() => useSel.getState().set([row.node.id])}>
                  {on && (
                    <AddProp
                      label="Add a property"
                      taken={tracksOf(row.steps).map((t) => t.prop)}
                      onPick={(p) => addTrack(row, p)}
                    />
                  )}
                </Name>
                <div className="relative mr-4 h-full flex-1">
                  <button
                    type="button"
                    aria-label={`${layerName(row.node)}: starts at ${secs(a.delay)}, takes ${secs(a.duration)}`}
                    onPointerDown={(e) =>
                      drag(
                        e,
                        row,
                        (ms) => ({ a: { delay: Math.max(0, a.delay + ms) } }),
                        () => useSel.getState().set([row.node.id]),
                      )
                    }
                    className={cx(
                      'absolute top-2 h-4 cursor-grab touch-none rounded-[5px] outline-none transition-colors motion focus-visible:shadow-[0_0_0_1.5px_var(--selection)] active:cursor-grabbing',
                      on
                        ? 'bg-accent-subtle shadow-[inset_0_0_0_1px_var(--accent)]'
                        : 'bg-[var(--press)] hover:bg-[var(--hover)]',
                    )}
                    style={{ left: pct(a.delay), width: pct(a.duration) }}
                  />
                  {a.repeat !== 'once' && (
                    <span
                      aria-hidden
                      className="pointer-events-none absolute top-2 right-0 h-4 rounded-[5px] bg-[var(--hover)] opacity-60"
                      style={{ left: `calc(${pct(a.delay + a.duration)} + 2px)` }}
                    />
                  )}
                  <span
                    aria-hidden
                    data-edge
                    onPointerDown={(e) => drag(e, row, (ms) => ({ a: { duration: Math.max(20, a.duration + ms) } }))}
                    className="absolute top-1.5 h-5 w-2.5 -translate-x-1/2 cursor-ew-resize touch-none"
                    style={{ left: pct(a.delay + a.duration) }}
                  />
                </div>
              </div>
              {on &&
                tracksOf(row.steps).map(({ prop, keys }) => {
                  const rest = restOf(prop, row.node.style.find(([k]) => k === prop)?.[1])
                  const here = offset(row, time)
                  const inside = time >= row.a.delay && time <= row.a.delay + row.a.duration + 1
                  const k = inside ? keys.find((x) => Math.abs(x.at - here) < 0.6) : undefined
                  const now = k?.value ?? valueAt(keys, here, rest)
                  return (
                    <div key={prop} className="flex h-7 items-center" data-track={prop}>
                      <div className="flex shrink-0 items-center gap-1 pr-2 pl-6" style={{ width: NAME_W }}>
                        <span className="min-w-0 flex-1 truncate text-ink-2">{labelOf(prop)}</span>
                        <Value label={labelOf(prop)} prop={prop} value={now} onCommit={(v) => putKey(row, prop, v)} />
                        <Tip label={k ? 'Remove this keyframe' : 'Keyframe here'}>
                          <button
                            type="button"
                            aria-label={`${k ? 'Remove the' : 'Add a'} keyframe of ${labelOf(prop)}`}
                            onClick={() =>
                              k ? void save(row, { steps: dropKey(row.steps, prop, k.at) }) : putKey(row, prop, now)
                            }
                            className="flex size-6 items-center justify-center rounded-[6px] outline-none hover:bg-[var(--hover)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]"
                          >
                            <span
                              aria-hidden
                              className={cx(
                                'size-[7px] rotate-45 rounded-[1.5px]',
                                k ? 'bg-ink' : 'shadow-[inset_0_0_0_1.25px_var(--text-3)]',
                              )}
                            />
                          </button>
                        </Tip>
                      </div>
                      <div className="relative mr-4 h-full flex-1">
                        <span
                          aria-hidden
                          className="absolute top-1/2 h-px bg-[var(--border)]"
                          style={{
                            left: pct(a.delay + ((keys[0]?.at ?? 0) / 100) * a.duration),
                            width: pct((((keys.at(-1)?.at ?? 0) - (keys[0]?.at ?? 0)) / 100) * a.duration),
                          }}
                        />
                        {keys.map((x, i) => {
                          const picked = !draft && key?.prop === prop && Math.abs(key.at - x.at) < 0.02
                          const t = a.delay + (x.at / 100) * a.duration
                          return (
                            <button
                              // biome-ignore lint/suspicious/noArrayIndexKey: a key being dragged changes its time, not its place
                              key={i}
                              type="button"
                              aria-pressed={picked}
                              aria-label={`${labelOf(prop)} ${shown(prop, x.value)} at ${secs(t)}`}
                              onPointerDown={(e) =>
                                drag(
                                  e,
                                  row,
                                  (ms) => {
                                    const to = Math.min(100, Math.max(0, x.at + (ms / a.duration) * 100))
                                    return { steps: moveKey(row.steps, prop, x.at, Math.round(to * 100) / 100) }
                                  },
                                  () => {
                                    setKeySel({ prop, at: x.at })
                                    setPlaying(false)
                                    setTime(t)
                                  },
                                )
                              }
                              onKeyDown={(e) => {
                                if (e.key !== 'Enter') return
                                setKeySel({ prop, at: x.at })
                                setTime(t)
                              }}
                              className="absolute top-1/2 flex size-5 -translate-x-1/2 -translate-y-1/2 cursor-grab touch-none items-center justify-center outline-none [&:focus-visible>span]:shadow-[0_0_0_2px_var(--selection)]"
                              style={{ left: pct(t) }}
                            >
                              <span
                                aria-hidden
                                className={cx('size-2 rotate-45 rounded-[1.5px]', picked ? 'bg-accent' : 'bg-ink-2')}
                              />
                            </button>
                          )
                        })}
                      </div>
                    </div>
                  )
                })}
            </div>
          )
        })}
        <div aria-hidden className="pointer-events-none absolute top-5 bottom-0" style={{ left: NAME_W, right: 16 }}>
          <span className="absolute inset-y-0 w-px bg-ink opacity-40" style={{ left: pct(time) }} />
        </div>
      </div>
    </section>
  )
}

function Name({
  text,
  on,
  onClick,
  children,
}: {
  text: string
  on?: boolean
  onClick?: () => void
  children?: React.ReactNode
}) {
  return (
    <div className="flex shrink-0 items-center gap-1 pr-2 pl-3" style={{ width: NAME_W }}>
      <button
        type="button"
        onClick={onClick}
        className={cx(
          'min-w-0 flex-1 truncate text-left outline-none focus-visible:underline',
          on ? 'font-medium text-ink' : 'text-ink-2 hover:text-ink',
        )}
      >
        {text}
      </button>
      {children}
    </div>
  )
}

function Value({
  label,
  prop,
  value,
  onCommit,
}: {
  label: string
  prop: string
  value: string
  onCommit: (v: string) => void
}) {
  const [text, setText] = useState<string | null>(null)
  const put = () => {
    const v = text === null ? null : typed(prop, text)
    setText(null)
    if (v !== null && v !== value) onCommit(v)
  }
  return (
    <input
      aria-label={label}
      value={text ?? shown(prop, value)}
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setText(e.target.value)}
      onBlur={put}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur()
        if (e.key === 'Escape') setText(null)
      }}
      className="h-6 w-[62px] rounded-[6px] bg-transparent px-1.5 text-right text-ink tabular-nums outline-none hover:bg-[var(--hover)] focus:bg-surface-2 focus:shadow-[inset_0_0_0_1px_var(--selection)]"
    />
  )
}

const MENU = 'pop glass-pop z-50 min-w-[168px] p-1 text-[12.5px] text-ink'
const ITEM =
  'flex h-8 cursor-default items-center rounded-control px-2 outline-none data-[highlighted]:bg-[var(--hover)]'

function AddProp({
  label,
  text,
  taken,
  onPick,
}: {
  label: string
  text?: string
  taken: string[]
  onPick: (prop: string) => void
}) {
  const left = PROPS.filter((p) => !taken.includes(p.prop))
  if (!left.length) return null
  return (
    <Menu.Root>
      <Menu.Trigger asChild>
        <button
          type="button"
          aria-label={label}
          className="flex h-6 items-center gap-1 rounded-[6px] px-1 text-ink-2 outline-none hover:bg-[var(--hover)] hover:text-ink focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]"
        >
          <I.plus size={14} />
          {text && <span className="pr-1">{text}</span>}
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content side="top" align="start" sideOffset={4} className={MENU}>
          {left.map((p) => (
            <Menu.Item key={p.prop} className={ITEM} onSelect={() => onPick(p.prop)}>
              {p.label}
            </Menu.Item>
          ))}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

function PickMenu({
  label,
  text,
  options,
  onPick,
}: {
  label: string
  text: string
  options: { value: string; label: string }[]
  onPick: (v: string) => void
}) {
  return (
    <Menu.Root>
      <Menu.Trigger asChild>
        <button
          type="button"
          aria-label={`${label}: ${text}`}
          className="flex h-7 max-w-[180px] items-center gap-1 rounded-[6px] px-2 text-ink-2 outline-none hover:bg-[var(--hover)] hover:text-ink focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]"
        >
          <span className="truncate">{text}</span>
          <I.chevronDown size={12} />
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content side="top" align="end" sideOffset={4} className={MENU}>
          {options.map((o) => (
            <Menu.Item key={o.value} className={ITEM} onSelect={() => onPick(o.value)}>
              {o.label}
            </Menu.Item>
          ))}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}
