// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Inspector controls for advanced editing (step 11, D-161): flex and grid alignment, wrap and
 * tracks; resizing inside a flex parent (fixed, hug, fill); constraints for absolutely placed
 * layers; gradient fills; effects (shadow, blur, backdrop blur, filters, blend mode).
 */

import { useState } from 'react'
import { commands } from '../bindings'
import { combine } from '../canvas/Pen'
import { rootOf, worldRect } from '../canvas/selection'
import type { BoolOp } from '../canvas/vector'
import { useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { styleOf } from '../doc/types'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, Segmented } from '../ui/kit'
import { Choice, ColorField, NumField, Prop, Row, Section, TextField } from './fields'

type Set = (prop: string) => (val: string | null) => void
type Many = (styles: Record<string, string | null>) => void

// ---------- alignment ----------

const ALIGN_POINTS = ['flex-start', 'center', 'flex-end'] as const
const norm = (v: string | undefined, fallback: string) =>
  !v || v === 'normal' ? fallback : v === 'start' ? 'flex-start' : v === 'end' ? 'flex-end' : v

/**
 * Interactive 3×3 alignment matrix (inspired by OpenPencil / Figma auto-layout), paired with a
 * Spread (space-between) and Stretch toggle — replaces two cramped 4-option text strips in the narrow 260 px inspector.
 */
function AlignMatrix({
  justify,
  align,
  column,
  onPick,
}: {
  justify: string
  align: string
  column: boolean
  onPick: (justify: string | null, align: string | null) => void
}) {
  const spaceBetween = justify === 'space-between'
  return (
    <div className="flex items-center gap-1.5">
      <fieldset
        aria-label="Alignment grid"
        className="m-0 grid size-[60px] shrink-0 grid-cols-3 grid-rows-3 rounded-control border-0 bg-surface-2 p-1 shadow-[inset_0_0_0_1px_var(--hairline)]"
      >
        {ALIGN_POINTS.map((rowVal) =>
          ALIGN_POINTS.map((colVal) => {
            const jVal = column ? rowVal : colVal
            const aVal = column ? colVal : rowVal
            // Stretch fills the cross axis, so the main-axis position lights as a full line of dots.
            const active =
              (spaceBetween ? jVal === 'flex-start' : justify === jVal) && (align === aVal || align === 'stretch')
            const label = `Align ${rowVal.replace('flex-', '')} ${colVal.replace('flex-', '')}`
            return (
              <button
                key={`${rowVal}-${colVal}`}
                type="button"
                aria-label={label}
                aria-pressed={active}
                title={label}
                onClick={() => onPick(jVal === 'flex-start' ? null : jVal, aVal)}
                className="grid place-items-center rounded-[4px] hover:bg-[var(--hover)]"
              >
                <span
                  aria-hidden
                  className={
                    active ? 'size-[6px] rounded-full bg-accent' : 'size-[3.5px] rounded-full bg-ink-3 opacity-70'
                  }
                />
              </button>
            )
          }),
        )}
      </fieldset>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <Button
          size="sm"
          variant={spaceBetween ? 'secondary' : 'ghost'}
          className="w-full justify-start px-2!"
          aria-pressed={spaceBetween}
          aria-label="Spread: space between"
          title="Space between: spread children along the main axis"
          onClick={() => onPick(spaceBetween ? null : 'space-between', align === 'stretch' ? null : align)}
        >
          Spread
        </Button>
        <Button
          size="sm"
          variant={align === 'stretch' ? 'secondary' : 'ghost'}
          className="w-full justify-start px-2!"
          aria-pressed={align === 'stretch'}
          aria-label="Stretch: fill the cross axis"
          title="Stretch children across the cross axis"
          onClick={() => onPick(justify === 'flex-start' ? null : justify, align === 'stretch' ? 'flex-start' : null)}
        >
          Stretch
        </Button>
      </div>
    </div>
  )
}

export function AlignFields({
  declared,
  computed,
  grid,
  set,
  setMany,
}: {
  declared: Record<string, string>
  computed: Record<string, string>
  grid: boolean
  set: Set
  setMany?: Many
}) {
  const justify = norm(declared['justify-content'] ?? computed['justify-content'], 'flex-start')
  const align = norm(declared['align-items'] ?? computed['align-items'], 'stretch')
  const column = (declared['flex-direction'] ?? computed['flex-direction'] ?? 'row').startsWith('column')
  const cols = /repeat\((\d+)/.exec(declared['grid-template-columns'] ?? '')?.[1]
  const rows = /repeat\((\d+)/.exec(declared['grid-template-rows'] ?? '')?.[1]
  const wrap = (declared['flex-wrap'] ?? computed['flex-wrap']) === 'wrap'
  const writeBoth = (j: string | null, a: string | null) => {
    if (setMany) setMany({ 'justify-content': j, 'align-items': a })
    else {
      set('justify-content')(j)
      set('align-items')(a)
    }
  }
  return (
    <>
      <Prop label="Align">
        <AlignMatrix justify={justify} align={align} column={column} onPick={writeBoth} />
      </Prop>
      {grid ? (
        <Row>
          <NumField
            label="Columns"
            unit=""
            min={1}
            max={24}
            value={cols}
            placeholder="auto"
            onCommit={(v) =>
              set('grid-template-columns')(
                v ? `repeat(${Math.max(1, Math.round(Number.parseFloat(v)))}, minmax(0, 1fr))` : null,
              )
            }
          />
          <NumField
            label="Rows"
            unit=""
            min={1}
            max={24}
            value={rows}
            placeholder="auto"
            onCommit={(v) =>
              set('grid-template-rows')(v ? `repeat(${Math.max(1, Math.round(Number.parseFloat(v)))}, auto)` : null)
            }
          />
        </Row>
      ) : (
        <Prop label="Wrap">
          <Segmented
            label="Wrap"
            size="sm"
            stretch
            value={wrap ? 'wrap' : 'nowrap'}
            onChange={(v) => set('flex-wrap')(v === 'wrap' ? 'wrap' : null)}
            options={[
              { value: 'nowrap', label: 'One line' },
              { value: 'wrap', label: 'Wrap' },
            ]}
          />
        </Prop>
      )}
    </>
  )
}

// ---------- resizing inside a flex parent ----------

type Mode = 'fixed' | 'hug' | 'fill'

export function Resizing({ id, declared, setMany }: { id: string; declared: Record<string, string>; setMany: Many }) {
  const nodes = useDoc((s) => s.nodes)
  const parent = nodes.get(id)?.parent
  const p = parent ? nodes.get(parent) : undefined
  if (!p) return null
  const ps = styleOf(p)
  const flexParent = (ps.display ?? '').includes('flex')
  const row = flexParent && !(ps['flex-direction'] ?? 'row').startsWith('column')
  const mode = (axis: 'width' | 'height'): Mode => {
    const main = (axis === 'width') === row
    if (flexParent && main && /^1\b/.test(declared.flex ?? '')) return 'fill'
    if (declared[axis] === '100%' || (flexParent && !main && declared['align-self'] === 'stretch')) return 'fill'
    if (declared[axis] === 'fit-content' || declared[axis] === undefined) return 'hug'
    return 'fixed'
  }
  const write = (axis: 'width' | 'height', m: Mode) => {
    const main = flexParent && (axis === 'width') === row
    const r = worldRect(id)
    const now = r ? `${Math.round(axis === 'width' ? r.w : r.h)}px` : null
    if (m === 'fill')
      setMany(main ? { flex: '1 1 0', [axis]: null, [`min-${axis}`]: '0' } : { [axis]: '100%', 'align-self': null })
    else if (m === 'hug') setMany({ [axis]: null, ...(main ? { flex: null } : {}) })
    else setMany({ [axis]: now, ...(main ? { flex: null } : {}) })
  }
  const opts = [
    { value: 'fixed' as const, label: 'Fixed' },
    { value: 'hug' as const, label: 'Hug' },
    { value: 'fill' as const, label: 'Fill' },
  ]
  return (
    <>
      <Prop label="Width">
        <Segmented
          label="Width resizing"
          size="sm"
          stretch
          value={mode('width')}
          onChange={(m) => write('width', m)}
          options={opts}
        />
      </Prop>
      <Prop label="Height">
        <Segmented
          label="Height resizing"
          size="sm"
          stretch
          value={mode('height')}
          onChange={(m) => write('height', m)}
          options={opts}
        />
      </Prop>
    </>
  )
}

// ---------- constraints ----------

type HPin = 'left' | 'right' | 'both' | 'center' | 'scale'

export function Constraints({
  id,
  declared,
  setMany,
}: {
  id: string
  declared: Record<string, string>
  setMany: Many
}) {
  const nodes = useDoc((s) => s.nodes)
  const parent = nodes.get(id)?.parent
  const r = worldRect(id)
  const pr = parent ? worldRect(parent) : null
  if (!r || !pr) return null
  const pin = (a: 'left' | 'top', b: 'right' | 'bottom'): HPin => {
    const va = declared[a] ?? ''
    if (va.includes('%') && !va.includes('calc')) return 'scale'
    if (va.startsWith('calc(50%')) return 'center'
    if (declared[a] !== undefined && declared[b] !== undefined) return 'both'
    if (declared[b] !== undefined) return 'right'
    return 'left'
  }
  const write = (horizontal: boolean, p: HPin) => {
    const [a, b, size] = horizontal ? (['left', 'right', 'width'] as const) : (['top', 'bottom', 'height'] as const)
    const off = horizontal ? r.x - pr.x : r.y - pr.y
    const len = horizontal ? r.w : r.h
    const plen = horizontal ? pr.w : pr.h
    const n = (v: number) => `${Math.round(v * 10) / 10}px`
    const pct = (v: number) => `${Math.round((v / plen) * 1000) / 10}%`
    if (p === 'left') setMany({ [a]: n(off), [b]: null, [size]: n(len) })
    else if (p === 'right') setMany({ [a]: null, [b]: n(plen - off - len), [size]: n(len) })
    else if (p === 'both') setMany({ [a]: n(off), [b]: n(plen - off - len), [size]: null })
    else if (p === 'center')
      setMany({ [a]: `calc(50% + ${n(off + len / 2 - plen / 2)} - ${n(len / 2)})`, [b]: null, [size]: n(len) })
    else setMany({ [a]: pct(off), [b]: null, [size]: pct(len) })
  }
  const opts = (h: boolean) => [
    { value: 'left' as const, label: h ? 'Left' : 'Top' },
    { value: 'right' as const, label: h ? 'Right' : 'Bottom' },
    { value: 'both' as const, label: h ? 'Left and right' : 'Top and bottom' },
    { value: 'center' as const, label: 'Center' },
    { value: 'scale' as const, label: 'Scale' },
  ]
  return (
    <Section title="Constraints">
      <Prop label="Horizontal">
        <Choice
          label="Horizontal constraint"
          value={pin('left', 'right')}
          options={opts(true)}
          onChange={(p) => write(true, p)}
        />
      </Prop>
      <Prop label="Vertical">
        <Choice
          label="Vertical constraint"
          value={pin('top', 'bottom')}
          options={opts(false)}
          onChange={(p) => write(false, p)}
        />
      </Prop>
    </Section>
  )
}

// ---------- gradient fills ----------

export interface Gradient {
  kind: 'linear' | 'radial'
  angle: number
  stops: { color: string; at: number }[]
}

/** Splits on commas outside parentheses. */
function commas(v: string): string[] {
  const out: string[] = []
  let depth = 0
  let cur = ''
  for (const c of v) {
    if (c === '(') depth++
    if (c === ')') depth--
    if (c === ',' && depth === 0) {
      out.push(cur.trim())
      cur = ''
    } else cur += c
  }
  if (cur.trim()) out.push(cur.trim())
  return out
}

export function parseGradient(v: string | undefined): Gradient | null {
  const m = /^(linear|radial)-gradient\((.*)\)$/s.exec((v ?? '').trim())
  if (!m) return null
  const parts = commas(m[2] ?? '')
  const g: Gradient = { kind: m[1] as Gradient['kind'], angle: 180, stops: [] }
  const head = parts[0] ?? ''
  if (/deg$/.test(head)) {
    g.angle = Number.parseFloat(head)
    parts.shift()
  } else if (/^to /.test(head)) {
    const dir: Record<string, number> = { 'to top': 0, 'to right': 90, 'to bottom': 180, 'to left': 270 }
    g.angle = dir[head] ?? 180
    parts.shift()
  } else if (g.kind === 'radial' && /circle|ellipse|at /.test(head)) parts.shift()
  parts.forEach((p, i) => {
    const at = /\s(-?[\d.]+)%$/.exec(p)
    g.stops.push({
      color: at ? p.slice(0, at.index).trim() : p,
      at: at ? Number(at[1]) : Math.round((i / Math.max(1, parts.length - 1)) * 100),
    })
  })
  return g.stops.length >= 2 ? g : null
}

export function gradientValue(g: Gradient): string {
  const stops = [...g.stops].sort((a, b) => a.at - b.at).map((s) => `${s.color} ${Math.round(s.at)}%`)
  return g.kind === 'linear'
    ? `linear-gradient(${Math.round(g.angle)}deg, ${stops.join(', ')})`
    : `radial-gradient(circle, ${stops.join(', ')})`
}

export function FillField({
  value,
  computed,
  onCommit,
}: {
  value: string | undefined
  computed: boolean
  onCommit: (v: string | null, gradient: boolean) => void
}) {
  const g = parseGradient(value)
  const kind = g ? g.kind : 'solid'
  const solid = g ? undefined : value
  const write = (next: Gradient) => onCommit(gradientValue(next), true)
  return (
    <div className="space-y-2">
      <Segmented
        label="Fill type"
        size="sm"
        stretch
        value={kind}
        onChange={(k) => {
          if (k === 'solid') onCommit(g?.stops[0]?.color ?? null, false)
          else
            write({
              kind: k,
              angle: g?.angle ?? 180,
              stops: g?.stops ?? [
                { color: solid ?? '#ffffff', at: 0 },
                { color: '#000000', at: 100 },
              ],
            })
        }}
        options={[
          { value: 'solid', label: 'Solid' },
          { value: 'linear', label: 'Linear' },
          { value: 'radial', label: 'Radial' },
        ]}
      />
      {!g ? (
        <ColorField label="Fill" value={solid} computed={computed} onCommit={(v) => onCommit(v, false)} />
      ) : (
        <div className="space-y-1.5" data-gradient>
          <div
            className="h-5 rounded-control shadow-[inset_0_0_0_1px_var(--hairline)]"
            style={{ background: gradientValue({ ...g, kind: 'linear', angle: 90 }) }}
          />
          {g.kind === 'linear' && (
            <NumField
              label="Angle"
              unit="deg"
              step={15}
              value={`${g.angle}deg`}
              onCommit={(v) => v && write({ ...g, angle: Number.parseFloat(v) })}
            />
          )}
          {g.stops.map((s, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: stops are positional
            <div key={i} className="flex items-center gap-1.5">
              <div className="min-w-0 flex-1">
                <ColorField
                  label={`Stop ${i + 1}`}
                  value={s.color}
                  computed={false}
                  onCommit={(c) =>
                    c && write({ ...g, stops: g.stops.map((x, j) => (j === i ? { ...x, color: c } : x)) })
                  }
                />
              </div>
              <div className="w-[72px]">
                <NumField
                  label="At"
                  unit="%"
                  min={0}
                  max={100}
                  value={`${s.at}%`}
                  onCommit={(v) =>
                    v &&
                    write({ ...g, stops: g.stops.map((x, j) => (j === i ? { ...x, at: Number.parseFloat(v) } : x)) })
                  }
                />
              </div>
              <button
                type="button"
                aria-label={`Remove stop ${i + 1}`}
                disabled={g.stops.length <= 2}
                onClick={() => write({ ...g, stops: g.stops.filter((_, j) => j !== i) })}
                className="flex size-6 shrink-0 items-center justify-center rounded-control text-ink-3 hover:bg-[var(--hover)] hover:text-ink disabled:opacity-30"
              >
                <I.minus size={13} />
              </button>
            </div>
          ))}
          <button
            type="button"
            onClick={() => {
              const last = g.stops[g.stops.length - 1]
              write({ ...g, stops: [...g.stops, { color: last?.color ?? '#888888', at: 100 }] })
            }}
            className="flex h-7 items-center gap-1.5 rounded-control px-1.5 text-[12px] text-ink-2 hover:bg-[var(--hover)] hover:text-ink"
          >
            <I.plus size={13} /> Add stop
          </button>
        </div>
      )}
    </div>
  )
}

// ---------- effects ----------

const SHADOWS = [
  { value: 'none', label: 'None' },
  { value: '0 1px 2px rgb(0 0 0 / 0.08)', label: 'Small' },
  { value: '0 4px 12px rgb(0 0 0 / 0.1), 0 1px 2px rgb(0 0 0 / 0.06)', label: 'Medium' },
  { value: '0 16px 40px rgb(0 0 0 / 0.14), 0 2px 6px rgb(0 0 0 / 0.08)', label: 'Large' },
]
const BLENDS = [
  'normal',
  'multiply',
  'screen',
  'overlay',
  'darken',
  'lighten',
  'color-dodge',
  'color-burn',
  'soft-light',
  'hard-light',
  'difference',
  'exclusion',
  'hue',
  'saturation',
  'color',
  'luminosity',
]

/** `blur(4px) saturate(1.2)` as a map of function to argument, in order. */
function filters(v: string | undefined): Map<string, string> {
  const m = new Map<string, string>()
  for (const f of (v ?? '').matchAll(/([a-z-]+)\(([^)]*)\)/g)) m.set(f[1] as string, f[2] as string)
  return m
}
const filterValue = (m: Map<string, string>) => (m.size ? [...m].map(([k, v]) => `${k}(${v})`).join(' ') : null)

export function EffectsSection({ declared, set }: { declared: Record<string, string>; set: Set }) {
  const f = filters(declared.filter)
  const bf = filters(declared['backdrop-filter'])
  const setFilter =
    (prop: 'filter' | 'backdrop-filter', map: Map<string, string>, fn: string) => (v: string | null) => {
      const next = new Map(map)
      const neutral = fn === 'blur' || fn === 'grayscale' ? 0 : 1
      if (v === null || v === '' || Number.parseFloat(v) === neutral) next.delete(fn)
      else next.set(fn, v)
      set(prop)(filterValue(next))
    }
  const shadow = declared['box-shadow']
  const preset = SHADOWS.find((s) => s.value === (shadow ?? 'none'))
  const count = [shadow, declared.filter, declared['backdrop-filter'], declared['mix-blend-mode']].filter(
    Boolean,
  ).length
  return (
    <Section title="Effects" collapsible count={count}>
      <Prop label="Shadow">
        <Choice
          label="Shadow"
          value={preset?.value ?? 'custom'}
          options={[...SHADOWS, ...(preset ? [] : [{ value: 'custom', label: 'Custom' }])]}
          onChange={(v) => v !== 'custom' && set('box-shadow')(v === 'none' ? null : v)}
        />
      </Prop>
      {shadow && !preset && <TextField label="Shadow" value={shadow} onCommit={set('box-shadow')} wide />}
      <Row>
        <NumField
          label="Blur"
          min={0}
          value={f.get('blur')}
          placeholder="0"
          onCommit={setFilter('filter', f, 'blur')}
        />
        <NumField
          label="Backdrop"
          min={0}
          value={bf.get('blur')}
          placeholder="0"
          onCommit={setFilter('backdrop-filter', bf, 'blur')}
        />
      </Row>
      <Row>
        <NumField
          label="Bright"
          unit=""
          step={0.05}
          min={0}
          value={f.get('brightness')}
          placeholder="1"
          onCommit={setFilter('filter', f, 'brightness')}
        />
        <NumField
          label="Saturate"
          unit=""
          step={0.05}
          min={0}
          value={f.get('saturate')}
          placeholder="1"
          onCommit={setFilter('filter', f, 'saturate')}
        />
      </Row>
      <Row>
        <NumField
          label="Contrast"
          unit=""
          step={0.05}
          min={0}
          value={f.get('contrast')}
          placeholder="1"
          onCommit={setFilter('filter', f, 'contrast')}
        />
        <NumField
          label="Gray"
          unit=""
          step={0.05}
          min={0}
          max={1}
          value={f.get('grayscale')}
          placeholder="0"
          onCommit={setFilter('filter', f, 'grayscale')}
        />
      </Row>
      <Prop label="Blend">
        <Choice
          label="Blend mode"
          value={declared['mix-blend-mode'] ?? 'normal'}
          options={BLENDS.map((b) => ({ value: b, label: b[0]?.toUpperCase() + b.slice(1).replace('-', ' ') }))}
          onChange={(v) => set('mix-blend-mode')(v === 'normal' ? null : v)}
        />
      </Prop>
    </Section>
  )
}

// ---------- vectors and booleans ----------

const BOOLS: { op: BoolOp; label: string }[] = [
  { op: 'union', label: 'Union' },
  { op: 'subtract', label: 'Subtract' },
  { op: 'intersect', label: 'Intersect' },
  { op: 'exclude', label: 'Exclude' },
]

export function CombineSection({ ids }: { ids: string[] }) {
  const [error, setError] = useState<string | null>(null)
  return (
    <Section title="Combine">
      <div className="grid grid-cols-2 gap-1.5">
        {BOOLS.map((b) => (
          <Button
            key={b.op}
            size="sm"
            variant="ghost"
            onClick={() => {
              setError(null)
              combine(b.op, ids).catch((e) => setError(String(e instanceof Error ? e.message : e)))
            }}
          >
            {b.label}
          </Button>
        ))}
      </div>
      {error && (
        <p role="alert" className="mt-2 text-[11.5px] leading-[16px] text-danger">
          {error}
        </p>
      )}
    </Section>
  )
}

/** Fill and stroke of a vector, on its root `<svg>` (paths inherit them). */
export function VectorSection({ id }: { id: string }) {
  const n = useDoc((s) => s.nodes.get(id))
  if (!n?.svg) return null
  const tpl = document.createElement('template')
  tpl.innerHTML = n.svg
  const svg = tpl.content.querySelector('svg')
  if (!svg) return null
  const attr = (k: string) => svg.getAttribute(k) ?? undefined
  const write = (k: string, v: string | null) => {
    const frame = rootOf(useDoc.getState().nodes, id)
    if (!frame) return
    if (v === null) svg.removeAttribute(k)
    else svg.setAttribute(k, v)
    void useDoc.getState().ops(frame, [{ op: 'replace_html', id, html: svg.outerHTML }])
  }
  const paths = svg.querySelectorAll('path').length
  return (
    <Section title="Vector">
      <ColorField
        label="Fill"
        value={attr('fill') === 'none' ? undefined : attr('fill')}
        computed={false}
        onCommit={(v) => write('fill', v ?? 'none')}
      />
      <ColorField
        label="Stroke"
        value={attr('stroke') === 'none' ? undefined : attr('stroke')}
        computed={false}
        onCommit={(v) => write('stroke', v)}
      />
      <NumField
        label="Stroke"
        ariaLabel="Stroke width"
        min={0}
        step={0.5}
        value={attr('stroke-width')}
        placeholder="1"
        onCommit={(v) => write('stroke-width', v ? String(Number.parseFloat(v)) : null)}
      />
      {paths === 1 && (
        <Button
          size="sm"
          variant="ghost"
          icon={I.pen}
          className="w-full"
          onClick={() => useUi.getState().setPathEditing(id)}
        >
          Edit points
        </Button>
      )}
    </Section>
  )
}

// ---------- breakpoints, approval, mirrors (D-162) ----------

/** Which styles the inspector edits: the base, or a screen narrower than the frame. */
export function BreakpointBar({ frame }: { frame: string | null }) {
  const project = useDoc((s) => s.project?.id)
  const node = useDoc((s) => (frame ? s.nodes.get(frame) : undefined))
  const system = useSystem(project)
  const bp = useUi((s) => s.breakpoint)
  const width = node?.frame?.w ?? 0
  const screens = system.screens
    .filter((s): s is typeof s & { width: number } => s.width != null && s.width < width - 1)
    .sort((a, b) => b.width - a.width)
  if (!screens.length) return null
  return (
    <div className="border-t border-hairline px-4 py-3" data-breakpoints>
      <Segmented
        label="Breakpoint"
        size="sm"
        stretch
        value={String(bp && screens.some((s) => s.width === bp) ? bp : 'base')}
        onChange={(v) => useUi.getState().setBreakpoint(v === 'base' ? null : Number(v))}
        options={[
          { value: 'base', label: 'Base' },
          ...screens.map((s) => ({ value: String(s.width), label: s.name, hint: String(s.width) })),
        ]}
      />
      {bp && (
        <p className="mt-2 text-[11.5px] leading-[16px] text-ink-3">
          Changes apply when the frame is {bp}px wide or narrower (its mirrors show them).
        </p>
      )}
    </div>
  )
}

const APPROVAL = [
  { value: 'none', label: 'None' },
  { value: 'review', label: 'In review' },
  { value: 'changes', label: 'Changes' },
  { value: 'approved', label: 'Approved' },
] as const

export function FrameReview({ id }: { id: string }) {
  const n = useDoc((s) => s.nodes.get(id))
  const link = new Map(n?.link ?? [])
  const current = link.get('approval') ?? 'none'
  const write = (k: string, v: string | null) =>
    void useDoc.getState().ops(id, [{ op: 'set_link', ids: [id], link: { [k]: v } }])
  return (
    <Section title="Review">
      <Segmented
        label="Approval"
        size="sm"
        stretch
        columns={2}
        value={current}
        onChange={(v) => write('approval', v === 'none' ? null : v)}
        options={[...APPROVAL]}
      />
      <label className="flex items-center gap-2 pt-1 text-[12px] text-ink-2">
        <input
          type="checkbox"
          checked={link.get('mirrors') === 'on'}
          onChange={(e) => write('mirrors', e.target.checked ? 'on' : null)}
        />
        Show at every screen
      </label>
      {inTauri && (
        <form
          className="flex gap-1.5 pt-2"
          onSubmit={(e) => {
            e.preventDefault()
            const input = e.currentTarget.elements.namedItem('state') as HTMLInputElement
            const name = input.value.trim()
            const { project, pageId } = useDoc.getState()
            if (!name || !project || !pageId) return
            void commands.stateAdd(project.id, pageId, id, name).then(() => {
              input.value = ''
            })
          }}
        >
          <input
            name="state"
            aria-label="New state"
            placeholder="Add a state: empty, loading…"
            className="h-7 min-w-0 flex-1 rounded-control bg-surface-2 px-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none"
          />
          <Button size="sm" variant="ghost" type="submit">
            Add
          </Button>
        </form>
      )}
    </Section>
  )
}
