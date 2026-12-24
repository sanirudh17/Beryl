// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Inspector fields. Number fields scrub: drag the label sideways (Shift for steps of 10), or use
 * the arrow keys in the input. A scrub previews on every move and commits once on release.
 * Values that use a token (`var(--x)`) show as a chip until you edit them.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import * as Popover from '@radix-ui/react-popover'
import * as Slider from '@radix-ui/react-slider'
import { useEffect, useRef, useState } from 'react'
import { ColorPicker } from './ColorPicker'

export function Row({ children }: { children: React.ReactNode }) {
  return <div className="grid grid-cols-2 gap-2.5">{children}</div>
}

/** A labelled line: the name on the left, its control on the right. */
export function Prop({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="grid grid-cols-[68px_minmax(0,1fr)] items-center gap-3">
      <span className="t-secondary truncate text-ink-3">{label}</span>
      <div className="min-w-0">{children}</div>
    </div>
  )
}

export function Section({
  title,
  children,
  action,
  count,
  collapsible = false,
  startOpen = false,
}: {
  title: string
  children: React.ReactNode
  /** Opens a closed section, when its action adds a row inside it. */
  startOpen?: boolean
  action?: React.ReactNode
  /** Shown beside the title of a collapsible section. */
  count?: number
  /** Starts closed; the title opens it. */
  collapsible?: boolean
}) {
  const [opened, setOpen] = useState(!collapsible)
  const open = opened || !collapsible
  useEffect(() => {
    if (startOpen) setOpen(true)
  }, [startOpen])
  return (
    <section className="border-t border-hairline px-4 pt-4 pb-5">
      <div className={`flex h-5 items-center justify-between ${open ? 'mb-3.5' : ''}`}>
        {collapsible ? (
          <button
            type="button"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            className="t-label -my-1 -ml-2 flex h-7 items-center gap-1.5 rounded-[7px] pr-2.5 pl-2 text-ink transition-colors motion hover:bg-[var(--hover)]"
          >
            <svg
              width="10"
              height="10"
              viewBox="0 0 10 10"
              aria-hidden
              className={`text-ink-3 transition-transform motion ${open ? 'rotate-90' : ''}`}
            >
              <path d="M3.5 2l3 3-3 3" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
            </svg>
            {/* Trimmed to the cap height, so the letters centre on the chevron. */}
            <span className="cap">{title}</span>
            {count !== undefined && <span className="cap font-normal text-ink-3">{count}</span>}
          </button>
        ) : (
          <h3 className="t-label text-ink">{title}</h3>
        )}
        {action}
      </div>
      {open && <div className="space-y-3">{children}</div>}
    </section>
  )
}

const TOKEN = /^var\(--([\w-]+)\)$/

/** A chip for a token value; clicking it lets you edit the raw value. */
function TokenChip({ name, onEdit }: { name: string; onEdit: () => void }) {
  return (
    <button
      type="button"
      onClick={onEdit}
      title="Edit value"
      className="token-chip flex h-5 min-w-0 items-center truncate rounded-[5px] px-1.5 text-[11px] font-medium"
    >
      {name}
    </button>
  )
}

export function parseNum(v: string | undefined): { n: number; unit: string } | null {
  const m = /^(-?\d*\.?\d+)(px|%|em|rem|vh|vw|)$/.exec((v ?? '').trim())
  return m ? { n: Number(m[1]), unit: m[2] || '' } : null
}

const fmt = (n: number) => String(Math.round(n * 100) / 100)

interface NumProps {
  label: string
  /** The name read out, when the visible label is shorter ("T" for top padding). */
  ariaLabel?: string
  /** The value as declared or computed (`12px`, `1.4`, `var(--space-2)`, `auto`). */
  value: string | undefined
  /** Unit added to a bare number. */
  unit?: string
  min?: number
  max?: number
  step?: number
  placeholder?: string
  /** Shown dimmed when the value is computed rather than declared. */
  computed?: boolean
  onPreview?: (v: string) => void
  onCommit: (v: string | null) => void
}

export function NumField({
  label,
  ariaLabel,
  value,
  unit = 'px',
  min,
  max,
  step = 1,
  placeholder,
  computed,
  onPreview,
  onCommit,
}: NumProps) {
  const [draft, setDraft] = useState<string | null>(null)
  const [rawEdit, setRawEdit] = useState(false)
  const scrub = useRef<{ x: number; n: number; unit: string; last: string } | null>(null)
  const parsed = parseNum(value)
  const token = TOKEN.exec(value ?? '')?.[1]
  const clamp = (n: number) => Math.min(max ?? Number.POSITIVE_INFINITY, Math.max(min ?? Number.NEGATIVE_INFINITY, n))
  const withUnit = (n: number, u: string) => `${fmt(clamp(n))}${u}`

  const commitText = (t: string) => {
    const s = t.trim()
    setDraft(null)
    setRawEdit(false)
    if (s === (value ?? '')) return
    if (!s) return onCommit(null)
    // A bare number takes the field's unit.
    onCommit(/^-?\d*\.?\d+$/.test(s) ? `${s}${unit}` : s)
  }

  return (
    <div className="field flex h-[30px] min-w-0 items-center rounded-control bg-surface-2 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)]">
      <span
        className={`t-secondary min-w-7 shrink-0 select-none pr-1.5 pl-2 text-ink-3 ${parsed ? 'cursor-ew-resize' : ''}`}
        onPointerDown={(e) => {
          if (!parsed) return
          e.currentTarget.setPointerCapture(e.pointerId)
          scrub.current = { x: e.clientX, n: parsed.n, unit: parsed.unit || unit, last: value ?? '' }
        }}
        onPointerMove={(e) => {
          const s = scrub.current
          if (!s) return
          const d = Math.round((e.clientX - s.x) / 2) * step * (e.shiftKey ? 10 : 1)
          const v = withUnit(s.n + d, s.unit)
          if (v !== s.last) {
            s.last = v
            setDraft(v)
            onPreview?.(v)
          }
        }}
        onPointerUp={() => {
          const s = scrub.current
          scrub.current = null
          setDraft(null)
          if (s && s.last !== (value ?? '')) onCommit(s.last)
        }}
      >
        {label}
      </span>
      {token && !rawEdit && draft == null ? (
        <div className="min-w-0 flex-1 pr-1">
          <TokenChip name={token} onEdit={() => setRawEdit(true)} />
        </div>
      ) : (
        <input
          aria-label={ariaLabel ?? label}
          className={`t-num h-full min-w-0 flex-1 bg-transparent pr-2 text-[12px] outline-none ${computed && draft == null ? 'text-ink-3' : 'text-ink'}`}
          value={draft ?? (parsed ? `${fmt(parsed.n)}${parsed.unit === unit ? '' : parsed.unit}` : (value ?? ''))}
          placeholder={placeholder}
          // biome-ignore lint/a11y/noAutofocus: the raw editor opens from a click on the token chip
          autoFocus={rawEdit}
          onChange={(e) => setDraft(e.target.value)}
          onFocus={(e) => e.currentTarget.select()}
          onBlur={(e) => commitText(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur()
            else if (e.key === 'Escape') {
              setDraft(null)
              setRawEdit(false)
            } else if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && parsed) {
              e.preventDefault()
              const d = (e.key === 'ArrowUp' ? 1 : -1) * step * (e.shiftKey ? 10 : 1)
              const cur = parseNum(draft ?? '') ?? parsed
              const v = withUnit(cur.n + d, cur.unit || unit)
              setDraft(v.replace(new RegExp(`${unit}$`), ''))
              onCommit(v)
            }
          }}
        />
      )}
    </div>
  )
}

/** A colour: swatch (opens the OKLCH picker, D-156) and the written value or its token. */
export function ColorField({
  label,
  value,
  computed,
  onPreview,
  onCommit,
}: {
  label: string
  value: string | undefined
  computed?: boolean
  onPreview?: (v: string) => void
  onCommit: (v: string | null) => void
}) {
  const [draft, setDraft] = useState<string | null>(null)
  const [open, setOpen] = useState(false)
  const token = TOKEN.exec(value ?? '')?.[1]
  // A new value from the document replaces any picker preview.
  // biome-ignore lint/correctness/useExhaustiveDependencies: reset when the value changes
  useEffect(() => setDraft(null), [value])
  return (
    <Popover.Root
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        if (!o) setDraft(null)
      }}
    >
      <div className="flex h-[30px] min-w-0 items-center gap-1.5 rounded-control bg-surface-2 pr-2 pl-1 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)]">
        <Popover.Trigger asChild>
          <button
            type="button"
            aria-label={`${label} colour`}
            title={`${label} colour`}
            className="relative size-5 shrink-0 cursor-pointer rounded-[5px] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
          >
            <span
              className="checker block size-5 rounded-[5px] shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--text)_14%,transparent)]"
              style={{ background: draft ?? value ?? 'transparent' }}
              aria-hidden
            />
          </button>
        </Popover.Trigger>
        {token ? (
          <TokenChip name={token} onEdit={() => setOpen(true)} />
        ) : (
          <input
            aria-label={label}
            className={`t-num h-full min-w-0 flex-1 bg-transparent text-[12px] outline-none ${computed ? 'text-ink-3' : 'text-ink'}`}
            value={draft ?? value ?? ''}
            placeholder={`No ${label.toLowerCase()}`}
            onChange={(e) => setDraft(e.target.value)}
            onFocus={(e) => e.currentTarget.select()}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur()
              if (e.key === 'Escape') setDraft(null)
            }}
            onBlur={(e) => {
              const v = e.currentTarget.value.trim()
              setDraft(null)
              if (v !== (value ?? '')) onCommit(v || null)
            }}
          />
        )}
      </div>
      <Popover.Portal>
        <Popover.Content side="left" align="start" sideOffset={12} className="pop island z-50" data-picker-for={label}>
          <ColorPicker
            value={value}
            label={label}
            onPreview={(v) => {
              setDraft(v)
              onPreview?.(v)
            }}
            onCommit={(v) => {
              setDraft(null)
              if (v !== (value ?? null)) onCommit(v)
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

/** A free text value (font family, border, raw declarations). */
export function TextField({
  label,
  value,
  placeholder,
  onCommit,
  wide,
}: {
  label: string
  value: string | undefined
  placeholder?: string
  onCommit: (v: string | null) => void
  wide?: boolean
}) {
  const [draft, setDraft] = useState<string | null>(null)
  return (
    <label
      className={`flex h-[30px] min-w-0 items-center rounded-control bg-surface-2 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)] ${wide ? 'col-span-2' : ''}`}
    >
      <span className="t-secondary shrink-0 pr-1.5 pl-2 text-ink-3">{label}</span>
      <input
        aria-label={label}
        className="t-body h-full min-w-0 flex-1 truncate bg-transparent pr-2 text-[12px] text-ink outline-none"
        value={draft ?? value ?? ''}
        placeholder={placeholder}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur()
          if (e.key === 'Escape') setDraft(null)
        }}
        onBlur={(e) => {
          const v = e.currentTarget.value.trim()
          setDraft(null)
          if (v !== (value ?? '')) onCommit(v || null)
        }}
      />
    </label>
  )
}

/** A field-styled dropdown of named choices (screen, text style, token kind). */
export function Choice<T extends string>({
  label,
  value,
  options,
  onChange,
  placeholder = 'None',
}: {
  label: string
  value: T | null
  options: { value: T; label: string; hint?: string }[]
  onChange: (v: T) => void
  placeholder?: string
}) {
  const current = options.find((o) => o.value === value)
  return (
    <Menu.Root>
      <Menu.Trigger asChild>
        <button
          type="button"
          aria-label={`${label}: ${current?.label ?? placeholder}`}
          className="flex h-[30px] w-full min-w-0 items-center gap-2 rounded-control bg-surface-2 pr-1.5 pl-2 text-left shadow-[inset_0_0_0_1px_var(--hairline)] outline-none hover:shadow-[inset_0_0_0_1px_var(--border)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)] data-[state=open]:shadow-[inset_0_0_0_1px_var(--selection)]"
        >
          <span className={`min-w-0 flex-1 truncate text-[12px] ${current ? 'text-ink' : 'text-ink-3'}`}>
            {current?.label ?? placeholder}
          </span>
          {current?.hint && <span className="t-num shrink-0 text-[11px] text-ink-3">{current.hint}</span>}
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden className="shrink-0 text-ink-3">
            <path
              d="M2.5 3.75L5 6.25l2.5-2.5"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.4"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content side="bottom" align="start" sideOffset={6} className="pop glass-pop z-[60] min-w-52 p-1.5">
          <Menu.RadioGroup value={value ?? ''} onValueChange={(v) => onChange(v as T)}>
            {options.map((o) => (
              <Menu.RadioItem key={o.value} value={o.value} className="menu-row">
                <span className="min-w-0 flex-1 truncate">{o.label}</span>
                {o.hint && <span className="t-num shrink-0 text-[11px] text-ink-3">{o.hint}</span>}
                <span className="w-3.5 shrink-0">
                  <Menu.ItemIndicator>
                    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden className="text-accent">
                      <path
                        d="M3 7.5l2.5 2.5L11 4.5"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1.6"
                        strokeLinecap="round"
                      />
                    </svg>
                  </Menu.ItemIndicator>
                </span>
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

/** A slider with its number beside it: the design follows the drag, and is written on release. */
export function SliderField({
  label,
  value,
  min,
  max,
  step,
  unit,
  onPreview,
  onCommit,
}: {
  label: string
  value: number
  min: number
  max: number
  step: number
  unit: string
  onPreview: (v: number) => void
  onCommit: (v: number) => void
}) {
  const [drag, setDrag] = useState<number | null>(null)
  const [typed, setTyped] = useState<string | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: the document's value ends a drag
  useEffect(() => setDrag(null), [value])
  const shown = drag ?? value
  const commitTyped = () => {
    const n = Number.parseFloat(typed ?? '')
    setTyped(null)
    if (Number.isFinite(n)) onCommit(Math.max(min, Math.min(max, n)))
  }
  return (
    <div className="space-y-1" data-dial={label}>
      <span className="t-secondary block truncate text-ink-3">{label}</span>
      <div className="flex h-[30px] items-center gap-3">
        <Slider.Root
          className="relative flex h-5 min-w-0 flex-1 touch-none items-center"
          min={min}
          max={max}
          step={step}
          value={[shown]}
          onValueChange={([v]) => {
            if (v == null) return
            setDrag(v)
            onPreview(v)
          }}
          onValueCommit={([v]) => v != null && v !== value && onCommit(v)}
        >
          <Slider.Track className="slider-track relative h-1 flex-1 rounded-full">
            <Slider.Range className="slider-range absolute h-full rounded-full" />
          </Slider.Track>
          <Slider.Thumb
            aria-label={label}
            className="block size-3.5 rounded-full bg-white shadow-[0_0_0_1px_rgb(0_0_0/0.16),0_1px_3px_rgb(0_0_0/0.25)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
          />
        </Slider.Root>
        <input
          aria-label={`${label} value`}
          className="t-num h-[30px] w-[62px] shrink-0 rounded-control bg-surface-2 px-2 text-right text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus:shadow-[inset_0_0_0_1px_var(--selection)]"
          value={typed ?? `${shown}${unit}`}
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => setTyped(e.target.value)}
          onBlur={commitTyped}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur()
          }}
        />
      </div>
    </div>
  )
}
