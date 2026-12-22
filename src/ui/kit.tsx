// SPDX-License-Identifier: AGPL-3.0-only
/** Beryl's chrome primitives. One vocabulary for every screen. */

import * as RTooltip from '@radix-ui/react-tooltip'
import {
  type ButtonHTMLAttributes,
  forwardRef,
  type ReactNode,
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { shownKeys, useKeys } from '../state/keys'
import type { IconType } from './icons'
import { snapToPixels } from './pixelSnap'

export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(' ')

export interface Thumb {
  x: number
  y: number
  w: number
  h: number
  /** False for the first placement, which appears in place instead of sliding in from 0. */
  slide: boolean
}

/**
 * The sliding highlight behind segmented controls, panel tabs and the settings nav. Measures the
 * active item (matched by `selector` inside `ref`) when `key` changes, when the strip resizes and
 * once web fonts finish loading, so it never rests on a stale width (D-118).
 */
export function useThumb(ref: { current: HTMLElement | null }, selector: string, key: unknown) {
  const [thumb, setThumb] = useState<Thumb | null>(null)
  const observed = useRef<{ el: HTMLElement; ro: ResizeObserver; target?: HTMLElement } | null>(null)
  const measure = useCallback(
    (tries = 0): void => {
      const strip = ref.current
      // Content in a portal (a dialog) mounts a frame after it opens: look again shortly.
      if (!strip) {
        if (tries < 10) requestAnimationFrame(() => measure(tries + 1))
        return
      }
      if (observed.current?.el !== strip) {
        observed.current?.ro.disconnect()
        const ro = new ResizeObserver(() => measure())
        ro.observe(strip)
        observed.current = { el: strip, ro }
      }
      const el = strip.querySelector<HTMLElement>(selector)
      if (!el) {
        setThumb(null)
        return
      }
      // The chosen option can change size without the strip doing so (a font arriving): watch it.
      if (observed.current.target !== el) {
        if (observed.current.target) observed.current.ro.unobserve(observed.current.target)
        observed.current.ro.observe(el)
        observed.current.target = el
      }
      const next = { x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight }
      setThumb((t) =>
        t && t.x === next.x && t.y === next.y && t.w === next.w && t.h === next.h ? t : { ...next, slide: t !== null },
      )
    },
    [ref, selector],
  )
  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` is the change that moves the thumb
  useLayoutEffect(() => measure(), [measure, key])
  useLayoutEffect(() => {
    void document.fonts?.ready.then(() => measure())
    return () => {
      observed.current?.ro.disconnect()
      observed.current = null
    }
  }, [measure])
  return thumb
}

/**
 * Arrow-key movement for a radiogroup of buttons: arrows move focus and select, Home/End jump.
 * Only the checked radio is in the tab order (roving tabindex), as WAI-ARIA describes.
 */
export function radioKeys(e: React.KeyboardEvent<HTMLElement>) {
  const keys = ['ArrowRight', 'ArrowDown', 'ArrowLeft', 'ArrowUp', 'Home', 'End']
  if (!keys.includes(e.key)) return
  const radios = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('[role="radio"]'))
  const i = radios.indexOf(document.activeElement as HTMLButtonElement)
  if (i < 0) return
  e.preventDefault()
  const n = radios.length
  const forward = e.key === 'ArrowRight' || e.key === 'ArrowDown'
  const next = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : forward ? (i + 1) % n : (i - 1 + n) % n
  radios[next]?.focus()
  radios[next]?.click()
}

type Variant = 'ghost' | 'secondary' | 'ink' | 'accent'

const VARIANT: Record<Variant, string> = {
  ghost: 'text-ink-2 hover:bg-[var(--hover)] hover:text-ink active:bg-[var(--press)]',
  secondary: 'btn-secondary text-ink',
  ink: 'btn-ink',
  accent: 'bg-accent text-on-accent hover:bg-accent-hover',
}

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant
  icon?: IconType
  size?: 'sm' | 'md'
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = 'secondary', icon: Icon, size = 'md', className, children, type = 'button', ...rest },
  ref,
) {
  const iconOnly = Icon && !children
  const own = useRef<HTMLButtonElement | null>(null)
  // A text label is centred to the device pixel only on the pixel grid (D-146), with a leading
  // icon too: "Delete project" in a centred dialog sat a pixel high (D-204).
  useLayoutEffect(() => (own.current && !iconOnly ? snapToPixels(own.current) : undefined), [iconOnly])
  return (
    <button
      ref={(el) => {
        own.current = el
        if (typeof ref === 'function') ref(el)
        else if (ref) ref.current = el
      }}
      type={type}
      className={cx(
        'inline-flex shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-control font-medium transition-[background-color,color,box-shadow] motion',
        'disabled:pointer-events-none disabled:opacity-45',
        size === 'md' ? 'h-8 text-[13px]' : 'h-7 text-[12px]',
        iconOnly ? (size === 'md' ? 'w-8' : 'w-7') : size === 'md' ? 'px-3' : 'px-2.5',
        // A leading icon carries empty space inside its box: trim the padding on that side so the
        // content looks centred, not just measures centred.
        Icon && !iconOnly && (size === 'md' ? 'pl-2.5' : 'pl-2'),
        VARIANT[variant],
        className,
      )}
      {...rest}
    >
      {Icon && <Icon size={16} />}
      {typeof children === 'string' || typeof children === 'number' ? (
        <span className="cap">{children}</span>
      ) : (
        children
      )}
    </button>
  )
})

/** Keycaps: "Ctrl K" renders as two caps. */
const GLYPH: Record<string, string> = { Enter: '↵', Shift: '⇧', Up: '↑', Down: '↓', Left: '←', Right: '→' }

/** Keycaps: soft, filled and quiet; one cap per key, with symbols where Windows users know them. */
export function Kbd({ children, className, plain }: { children: string; className?: string; plain?: boolean }) {
  // Tooltips and menus name the default; people see what they changed it to. `plain` is as given.
  const keys = useKeys((s) => (plain ? children : shownKeys(s.custom, children)))
  if (!keys) return null
  return (
    <span className={cx('kbd-group inline-flex items-center gap-[3px]', className)}>
      {keys.split(' ').map((k, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: caps are static and ordered
        <kbd key={i} className={cx('kbd', (GLYPH[k] ?? k).length === 1 && 'kbd-square')}>
          {GLYPH[k] ?? k}
        </kbd>
      ))}
    </span>
  )
}

export function Tip({
  label,
  keys,
  children,
  side = 'bottom',
}: {
  label: string
  keys?: string
  children: ReactNode
  side?: 'top' | 'bottom' | 'left' | 'right'
}) {
  return (
    <RTooltip.Root>
      <RTooltip.Trigger asChild>{children}</RTooltip.Trigger>
      <RTooltip.Portal>
        <RTooltip.Content
          side={side}
          sideOffset={6}
          className="tip z-50 flex items-center gap-2 py-1 pr-1 pl-2 text-[12px] leading-4"
        >
          {label}
          {keys ? <Kbd className="tip-kbd">{keys}</Kbd> : <span className="w-1" />}
        </RTooltip.Content>
      </RTooltip.Portal>
    </RTooltip.Root>
  )
}

export interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  icon: IconType
  label: string
  keys?: string
  active?: boolean
  /** "fill": active state is a solid accent tile (tool rail); "soft": a tinted one. */
  tone?: 'soft' | 'fill'
  tipSide?: 'top' | 'bottom' | 'left' | 'right'
  iconSize?: number
}

export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(function IconButton(
  { icon: Icon, label, keys, active, tone = 'soft', tipSide, iconSize = 16, className, ...rest },
  ref,
) {
  return (
    <Tip label={label} keys={keys} side={tipSide}>
      <button
        ref={ref}
        type="button"
        aria-label={label}
        aria-pressed={active}
        className={cx(
          'inline-flex size-8 shrink-0 items-center justify-center rounded-control transition-[background-color,color,box-shadow] motion',
          active
            ? tone === 'fill'
              ? 'tool-on'
              : 'bg-accent-subtle text-accent'
            : 'text-ink-2 hover:bg-[var(--hover)] hover:text-ink active:bg-[var(--press)]',
          'disabled:pointer-events-none disabled:opacity-45',
          className,
        )}
        {...rest}
      >
        <Icon size={iconSize} />
      </button>
    </Tip>
  )
})

/**
 * A segmented choice with a thumb that slides to the selected option.
 *
 * In narrow panels or small viewports (where the options would otherwise crowd or overlap),
 * automatically switches to a clean 2-column grid so every label stays legible and never clips.
 */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
  size = 'md',
  stretch,
  columns,
  oneRow,
  optical,
  even,
}: {
  value: T
  /** An icon-only option (empty label) is named by `title`, read out and shown on hover. */
  options: { value: T; label: string; icon?: IconType; title?: string; hint?: string }[]
  onChange: (v: T) => void
  label: string
  size?: 'sm' | 'md'
  stretch?: boolean
  /** Force a multi-column grid (e.g. 2×2 for 4 longer labels in narrow inspector panels). */
  columns?: 2
  /** Never fold into a grid: tabs that must stay one row (the Export dialog's kinds). */
  oneRow?: boolean
  /** Lift mostly-lowercase labels to their optical centre in the thumb (`.optical`). */
  optical?: boolean
  /** Small, 28.8 px tall: its 22.4 px options leave an even number of device pixels around a
   * 16 px label at 100 and 125% scale, so the label centres exactly. The agent's Connection
   * switch (D-204). */
  even?: boolean
}) {
  const wrap = useRef<HTMLDivElement>(null)
  const [cramped, setCramped] = useState(false)
  const minRowWidth = useRef(0)

  // Measure whether the options actually fit in one horizontal row; when they don't, switch to a
  // 2-column grid (when 3+ options) instead of letting labels collide or clip.
  const canGrid = options.length >= 3 && !oneRow
  const grid = columns === 2 || (canGrid && cramped)

  useLayoutEffect(() => {
    const el = wrap.current
    if (!el) return
    const stopSnap = snapToPixels(el)
    if (columns === 2 || !canGrid) return stopSnap

    const check = () => {
      const avail = el.clientWidth
      if (!avail) return
      if (!el.dataset.segGrid) {
        const btns = el.querySelectorAll<HTMLButtonElement>('[role="radio"]')
        let overflowed = el.scrollWidth > avail + 1
        let needed = 8
        for (const b of btns) {
          // Only treat as cramped when the label actually overflows its own button box.
          const inner = b.querySelector<HTMLElement>('.seg-label')
          const textOver = inner ? inner.scrollWidth > inner.clientWidth + 1 : false
          if (b.scrollWidth > b.clientWidth + 1 || textOver) overflowed = true
          needed += Math.max(b.scrollWidth, (inner?.scrollWidth ?? 0) + 18) + 2
        }
        if (overflowed) {
          minRowWidth.current = Math.max(needed, avail + 8)
          setCramped(true)
        }
      } else if (minRowWidth.current > 0 && avail >= minRowWidth.current + 6) {
        setCramped(false)
      }
    }

    check()
    const ro = new ResizeObserver(check)
    ro.observe(el)
    return () => {
      ro.disconnect()
      stopSnap()
    }
  }, [columns, canGrid])

  const thumb = useThumb(wrap, '[aria-checked="true"]', grid ? null : value)

  if (grid) {
    return (
      <div
        ref={wrap}
        data-seg-grid="true"
        role="radiogroup"
        aria-label={label}
        onKeyDown={radioKeys}
        className="seg grid w-full grid-cols-2 gap-1 p-[var(--seg-inset)]"
      >
        {options.map((o) => {
          const on = o.value === value
          return (
            // biome-ignore lint/a11y/useSemanticElements: a styled radio button; radioKeys gives it arrow-key movement
            <button
              key={o.value}
              type="button"
              role="radio"
              aria-checked={on}
              aria-label={o.label ? undefined : (o.title ?? String(o.value))}
              title={o.title ?? (o.label || undefined)}
              tabIndex={on ? 0 : -1}
              onClick={() => onChange(o.value)}
              className={cx(
                'relative z-[1] flex min-w-0 items-center justify-center gap-1.5 overflow-x-clip rounded-[6px] px-2 font-medium whitespace-nowrap transition-colors motion',
                size === 'md' ? 'h-7 text-[12px]' : 'h-[26px] text-[12px]',
                on ? 'seg-thumb text-ink' : 'text-ink-2 hover:text-ink',
              )}
            >
              {o.icon && <o.icon size={14} />}
              {o.label != null && o.label !== '' && (
                <span className="seg-label truncate leading-[16px]">{o.label}</span>
              )}
            </button>
          )
        })}
      </div>
    )
  }

  return (
    <div
      ref={wrap}
      role="radiogroup"
      aria-label={label}
      onKeyDown={radioKeys}
      className={cx(
        'seg relative gap-0.5 p-[var(--seg-inset)]',
        stretch ? 'flex w-full' : 'inline-flex',
        size === 'md' ? 'h-8' : even ? 'h-[28.8px]' : 'h-7',
      )}
    >
      {thumb && (
        <span
          aria-hidden
          className="seg-thumb absolute top-[var(--seg-inset)] bottom-[var(--seg-inset)]"
          data-still={!thumb.slide || undefined}
          style={{ width: thumb.w, transform: `translateX(${thumb.x}px)`, left: 0 }}
        />
      )}
      {options.map((o) => {
        const on = o.value === value
        return (
          // biome-ignore lint/a11y/useSemanticElements: a styled radio button; radioKeys gives it arrow-key movement
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={on}
            aria-label={o.label ? undefined : (o.title ?? String(o.value))}
            title={o.title ?? (o.label || undefined)}
            tabIndex={on ? 0 : -1}
            onClick={() => onChange(o.value)}
            className={cx(
              'relative z-[1] flex items-center justify-center gap-1.5 overflow-x-clip whitespace-nowrap rounded-[6px] font-medium transition-colors motion',
              // Stretched options are equal, but never narrower than their label and its padding:
              // a long one ("Tablet 834") takes what it needs and the rest share what is left. The
              // widths do not depend on when the font arrives, so the thumb never starts too slim.
              stretch ? 'min-w-max flex-[1_1_0%] px-2.5' : 'px-3',
              size === 'md' ? 'min-w-16 text-[12px]' : 'text-[12px]',
              on ? 'text-ink' : 'text-ink-2 hover:text-ink',
            )}
          >
            {o.icon && <o.icon size={14} />}
            {o.label != null && o.label !== '' && (
              <span className={cx('seg-label truncate leading-[16px]', optical && 'optical')}>
                {o.label}
                {o.hint && (
                  <>
                    {' '}
                    <span className={cx('ml-0.5 font-normal tabular-nums', on ? 'text-ink-2' : 'text-ink-3')}>
                      {o.hint}
                    </span>
                  </>
                )}
              </span>
            )}
          </button>
        )
      })}
    </div>
  )
}

/** A vertical drag handle on an island's edge that resizes it; double-click restores the default. */
export function ResizeHandle({
  side,
  width,
  min,
  max,
  fallback,
  onResize,
  label,
}: {
  side: 'left' | 'right'
  width: number
  min: number
  max: number
  fallback: number
  onResize: (w: number) => void
  label: string
}) {
  const start = useRef<{ x: number; w: number } | null>(null)
  const clamp = useCallback((w: number) => Math.round(Math.min(max, Math.max(min, w))), [min, max])
  return (
    // biome-ignore lint/a11y/useSemanticElements: a draggable splitter has no native element
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={width}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId)
        start.current = { x: e.clientX, w: width }
      }}
      onPointerMove={(e) => {
        if (!start.current) return
        const dx = e.clientX - start.current.x
        onResize(clamp(start.current.w + (side === 'right' ? dx : -dx)))
      }}
      onPointerUp={() => {
        start.current = null
      }}
      onDoubleClick={() => onResize(fallback)}
      onKeyDown={(e) => {
        const step = e.shiftKey ? 32 : 8
        const grow = side === 'right' ? 'ArrowRight' : 'ArrowLeft'
        const shrink = side === 'right' ? 'ArrowLeft' : 'ArrowRight'
        if (e.key === grow) onResize(clamp(width + step))
        if (e.key === shrink) onResize(clamp(width - step))
      }}
      className={cx(
        'group absolute top-4 bottom-4 z-10 w-2 cursor-col-resize focus-visible:outline-none',
        side === 'right' ? '-right-1' : '-left-1',
      )}
    >
      <div className="mx-auto h-full w-0.5 rounded-full bg-transparent transition-colors motion group-hover:bg-accent group-focus-visible:bg-accent" />
    </div>
  )
}

/** A quiet empty state: what this place is for and the first thing to do. */
export function Empty({ art, title, children }: { art?: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-3 px-6 py-10 text-center">
      {art}
      <div>
        <p className="t-body font-medium text-ink">{title}</p>
        {children && <div className="t-secondary mx-auto mt-1 max-w-[30ch] text-ink-2">{children}</div>}
      </div>
    </div>
  )
}

/** A soft icon tile for empty states and menus. */
export function IconTile({ icon: Icon, size = 36 }: { icon: IconType; size?: number }) {
  return (
    <span className="icon-tile" style={{ width: size, height: size }}>
      <Icon size={Math.round(size * 0.5)} />
    </span>
  )
}

/** An on/off switch: the track fills with the accent, the knob slides (reduced motion: no slide). */
export function Switch({
  checked,
  onChange,
  label,
  disabled,
  className,
}: {
  checked: boolean
  onChange: (next: boolean) => void
  /** Read by screen readers; a visible label sits beside it in `SwitchRow`. */
  label: string
  disabled?: boolean
  className?: string
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx(
        'switch relative inline-flex h-[18px] w-8 shrink-0 items-center rounded-full p-[2px] transition-colors motion disabled:pointer-events-none disabled:opacity-45',
        checked ? 'bg-accent' : 'bg-[var(--switch-off)] hover:bg-[var(--switch-off-hover)]',
        className,
      )}
    >
      <span
        aria-hidden
        className={cx(
          'size-[14px] rounded-full bg-white shadow-[0_1px_2px_rgb(0_0_0/0.18)] transition-transform motion',
          checked ? 'translate-x-[14px]' : 'translate-x-0',
        )}
      />
    </button>
  )
}

/**
 * A setting that is on or off: its name, one line on what it means, the switch on the right.
 * The whole row toggles, so the target is the row, not the 32 px switch.
 */
export function SwitchRow({
  label,
  hint,
  checked,
  onChange,
  disabled,
}: {
  label: string
  hint?: ReactNode
  checked: boolean
  onChange: (next: boolean) => void
  disabled?: boolean
}) {
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the switch inside is the keyboard target; the row only widens the pointer target
    // biome-ignore lint/a11y/noStaticElementInteractions: as above
    <div
      className={cx('switch-row flex items-start gap-3 rounded-[7px] py-1.5', !disabled && 'cursor-pointer')}
      onClick={(e) => {
        if (disabled || (e.target as HTMLElement).closest('button,a')) return
        onChange(!checked)
      }}
    >
      <div className="min-w-0 flex-1">
        <div className="t-body text-ink">{label}</div>
        {hint && <div className="t-secondary text-ink-3">{hint}</div>}
      </div>
      <Switch checked={checked} onChange={onChange} label={label} disabled={disabled} className="mt-[1px]" />
    </div>
  )
}

/** A checkbox in the kit's look: a 14 px box, accent-filled with a tick when on. */
export function Check({
  checked,
  onChange,
  label,
  indeterminate,
  disabled,
}: {
  checked: boolean
  onChange: (next: boolean) => void
  label: string
  indeterminate?: boolean
  disabled?: boolean
}) {
  const on = checked || indeterminate
  return (
    // biome-ignore lint/a11y/useSemanticElements: a styled checkbox; a native one cannot take the kit's look
    <button
      type="button"
      role="checkbox"
      aria-checked={indeterminate ? 'mixed' : checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx(
        'check grid size-[14px] shrink-0 place-items-center rounded-[4px] transition-[background-color,box-shadow] motion disabled:opacity-45',
        on
          ? 'bg-accent text-on-accent'
          : 'bg-surface shadow-[inset_0_0_0_1px_var(--check-ring)] hover:shadow-[inset_0_0_0_1px_var(--text-3)]',
      )}
    >
      {indeterminate ? (
        <span aria-hidden className="h-[1.5px] w-[8px] rounded-full bg-current" />
      ) : (
        checked && (
          <svg aria-hidden width="10" height="10" viewBox="0 0 10 10" fill="none">
            <path
              d="M2 5.2 4.1 7.2 8 3"
              stroke="currentColor"
              strokeWidth="1.6"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        )
      )}
    </button>
  )
}
