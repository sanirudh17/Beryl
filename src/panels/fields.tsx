// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Inspector fields. Number fields scrub: drag the label sideways (Shift for steps of 10), or use
 * the arrow keys in the input. A scrub previews on every move and commits once on release.
 * Values that use a token (`var(--x)`) show as a chip until you edit them.
 */

import { useEffect, useRef, useState } from 'react'

export function Row({ children }: { children: React.ReactNode }) {
  return <div className="grid grid-cols-2 gap-2">{children}</div>
}

export function Section({
  title,
  children,
  action,
}: {
  title: string
  children: React.ReactNode
  action?: React.ReactNode
}) {
  return (
    <section className="border-t border-hairline px-3 pt-3 pb-3.5">
      <div className="mb-2.5 flex h-4 items-center justify-between">
        <h3 className="t-label text-ink">{title}</h3>
        {action}
      </div>
      <div className="space-y-2">{children}</div>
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
    <div className="field flex h-7 min-w-0 items-center rounded-control bg-surface-2 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)]">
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
          aria-label={label}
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

function toHex(c: string): string | null {
  const s = c.trim()
  if (/^#[0-9a-f]{6}$/i.test(s)) return s.toLowerCase()
  if (/^#[0-9a-f]{3}$/i.test(s)) return `#${[...s.slice(1)].map((ch) => ch + ch).join('')}`.toLowerCase()
  const m = /^rgba?\((\d+)[,\s]+(\d+)[,\s]+(\d+)/.exec(s)
  if (m) return `#${[m[1], m[2], m[3]].map((v) => Number(v).toString(16).padStart(2, '0')).join('')}`
  return null
}

/** A colour: swatch (opens the system picker) and the written value. */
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
  const token = TOKEN.exec(value ?? '')?.[1]
  const hex = toHex(value ?? '')
  const picked = useRef<string | null>(null)
  // A new value from the document replaces any picker preview.
  // biome-ignore lint/correctness/useExhaustiveDependencies: reset when the value changes
  useEffect(() => setDraft(null), [value])
  return (
    <div className="flex h-7 min-w-0 items-center gap-1.5 rounded-control bg-surface-2 pr-2 pl-1 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)]">
      <label className="relative size-5 shrink-0 cursor-pointer" title={`${label} colour`}>
        <span
          className="block size-5 rounded-[5px] shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--text)_14%,transparent)]"
          style={{ background: draft ?? value ?? 'transparent' }}
          aria-hidden
        />
        <input
          type="color"
          aria-label={`${label} colour`}
          className="absolute inset-0 cursor-pointer opacity-0"
          value={hex ?? '#000000'}
          onInput={(e) => {
            picked.current = e.currentTarget.value
            setDraft(e.currentTarget.value)
            onPreview?.(e.currentTarget.value)
          }}
          onChange={(e) => {
            picked.current = e.currentTarget.value
          }}
          onBlur={() => {
            if (picked.current && picked.current !== hex) onCommit(picked.current)
            picked.current = null
          }}
        />
      </label>
      {token ? (
        <span className="token-chip flex h-5 min-w-0 items-center truncate rounded-[5px] px-1.5 text-[11px] font-medium">
          {token}
        </span>
      ) : (
        <input
          aria-label={label}
          className={`t-num h-full min-w-0 flex-1 bg-transparent text-[12px] outline-none ${computed ? 'text-ink-3' : 'text-ink'}`}
          value={draft ?? value ?? ''}
          placeholder="None"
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
      className={`flex h-7 min-w-0 items-center rounded-control bg-surface-2 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)] ${wide ? 'col-span-2' : ''}`}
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
