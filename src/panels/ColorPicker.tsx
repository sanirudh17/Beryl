// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The OKLCH colour picker (BUILD §11 Content, step 10; D-156): a lightness × chroma plane at the
 * chosen hue with the part outside sRGB shaded, hue and alpha sliders, the value as Hex or
 * OKLCH, the project's colour tokens, and "Add as token" for the colour being picked.
 */

import * as Slider from '@radix-ui/react-slider'
import { useEffect, useMemo, useRef, useState } from 'react'
import { changeDesign, designApi, tokenName, useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { formatHex, formatOklch, type Oklcha, oklchInGamut, oklchToHex, parseColor } from '../ui/color'
import { I } from '../ui/icons'
import { Button, cx, Segmented, Tip } from '../ui/kit'

/** The plane's chroma axis ends here: past every sRGB colour, short of P3's widest. */
const C_MAX = 0.37
const TOKEN_VAR = /^var\(--([\w-]+)\)$/

type Format = 'hex' | 'oklch'
const FORMAT_KEY = 'beryl.picker.format'

const write = (v: Oklcha, f: Format) => (f === 'hex' ? formatHex(v) : formatOklch(v))

/** Paints the L×C plane for one hue; colours outside sRGB show dimmed over a hatch. */
function paintPlane(canvas: HTMLCanvasElement, hue: number) {
  const w = canvas.width
  const h = canvas.height
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const img = ctx.createImageData(w, h)
  for (let y = 0; y < h; y++) {
    const l = 1 - y / (h - 1)
    for (let x = 0; x < w; x++) {
      const c = (x / (w - 1)) * C_MAX
      const inside = oklchInGamut({ l, c, h: hue })
      const hex = oklchToHex({ l, c, h: hue })
      const i = (y * w + x) * 4
      let r = Number.parseInt(hex.slice(1, 3), 16)
      let g = Number.parseInt(hex.slice(3, 5), 16)
      let b = Number.parseInt(hex.slice(5, 7), 16)
      if (!inside) {
        // A diagonal hatch over the nearest colour that fits, so the edge of sRGB reads.
        const stripe = (x + y) % 6 < 2
        const k = stripe ? 0.55 : 0.8
        const base = l > 0.6 ? 245 : 30
        r = Math.round(r * k + base * (1 - k))
        g = Math.round(g * k + base * (1 - k))
        b = Math.round(b * k + base * (1 - k))
      }
      img.data[i] = r
      img.data[i + 1] = g
      img.data[i + 2] = b
      img.data[i + 3] = 255
    }
  }
  ctx.putImageData(img, 0, 0)
}

const HUE_STOPS = Array.from({ length: 13 }, (_, i) => oklchToHex({ l: 0.72, c: 0.15, h: i * 30 })).join(', ')

export function ColorPicker({
  value,
  label,
  onPreview,
  onCommit,
}: {
  /** The written value: a colour, or `var(--token)`. */
  value: string | undefined
  label: string
  onPreview?: (v: string) => void
  onCommit: (v: string | null) => void
}) {
  const project = useDoc((s) => s.project?.id ?? null)
  const system = useSystem(project)
  const colours = system.tokens.filter((t) => t.kind === 'color')
  const token = TOKEN_VAR.exec(value ?? '')?.[1] ?? null
  const resolved = token ? (colours.find((t) => t.name === token)?.light ?? '') : (value ?? '')
  const start = useMemo(() => parseColor(resolved) ?? { l: 0.62, c: 0.12, h: 255, a: 1 }, [resolved])
  const [col, setCol] = useState<Oklcha>(start)
  const [format, setFormat] = useState<Format>(
    () => (/^oklch/i.test(resolved) ? 'oklch' : (localStorage.getItem(FORMAT_KEY) as Format | null)) ?? 'hex',
  )
  const [text, setText] = useState<string | null>(null)
  const [naming, setNaming] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const plane = useRef<HTMLCanvasElement>(null)
  const dragging = useRef(false)

  // A new value from outside (undo, another view) replaces the picker's state.
  useEffect(() => setCol(start), [start])
  useEffect(() => {
    const c = plane.current
    if (!c) return
    const id = requestAnimationFrame(() => paintPlane(c, col.h))
    return () => cancelAnimationFrame(id)
  }, [col.h])

  const out = write(col, format)
  const preview = (v: Oklcha) => {
    setCol(v)
    setText(null)
    onPreview?.(write(v, format))
  }
  const commit = (v: Oklcha = col) => onCommit(write(v, format))

  const fromPointer = (e: React.PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect()
    const x = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width))
    const y = Math.min(1, Math.max(0, (e.clientY - r.top) / r.height))
    return { ...col, c: x * C_MAX, l: 1 - y }
  }

  const addToken = async () => {
    if (!project || naming === null) return
    const name = tokenName(naming)
    if (!name) {
      setError('Use lowercase letters, digits and dashes.')
      return
    }
    try {
      await changeDesign(project, () => designApi.putToken(project, { name, kind: 'color', light: out }))
      onCommit(`var(--${name})`)
      setNaming(null)
      setError(null)
    } catch (e) {
      setError(String(e instanceof Error ? e.message : e))
    }
  }

  const thumbX = `${(Math.min(col.c, C_MAX) / C_MAX) * 100}%`
  const thumbY = `${(1 - col.l) * 100}%`
  const inside = oklchInGamut(col)

  return (
    <div className="flex w-[248px] flex-col gap-2.5 p-2.5" data-color-picker>
      <div
        role="slider"
        tabIndex={0}
        aria-label={`${label}: lightness and chroma`}
        aria-valuetext={`Lightness ${Math.round(col.l * 100)}%, chroma ${col.c.toFixed(3)}`}
        aria-valuenow={Math.round(col.l * 100)}
        className="relative h-[140px] cursor-crosshair touch-none overflow-hidden rounded-[6px] shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId)
          dragging.current = true
          preview(fromPointer(e))
        }}
        onPointerMove={(e) => dragging.current && preview(fromPointer(e))}
        onPointerUp={(e) => {
          if (!dragging.current) return
          dragging.current = false
          commit(fromPointer(e))
        }}
        onKeyDown={(e) => {
          const step = e.shiftKey ? 0.05 : 0.01
          const d: Record<string, Partial<Oklcha>> = {
            ArrowUp: { l: Math.min(1, col.l + step) },
            ArrowDown: { l: Math.max(0, col.l - step) },
            ArrowRight: { c: Math.min(C_MAX, col.c + step / 2) },
            ArrowLeft: { c: Math.max(0, col.c - step / 2) },
          }
          const ch = d[e.key]
          if (!ch) return
          e.preventDefault()
          const v = { ...col, ...ch }
          preview(v)
          commit(v)
        }}
      >
        <canvas ref={plane} width={232} height={140} className="block size-full" aria-hidden />
        <span
          className="pointer-events-none absolute size-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full shadow-[0_0_0_2px_#fff,0_0_0_3px_rgb(0_0_0/0.35),0_1px_4px_rgb(0_0_0/0.3)]"
          style={{ left: thumbX, top: thumbY, background: oklchToHex(col) }}
          aria-hidden
        />
      </div>

      <Slider.Root
        className="relative flex h-4 touch-none items-center"
        min={0}
        max={359}
        step={1}
        value={[Math.round(col.h)]}
        onValueChange={([h]) => preview({ ...col, h: h ?? 0 })}
        onValueCommit={([h]) => commit({ ...col, h: h ?? 0 })}
      >
        <Slider.Track
          className="relative h-2.5 flex-1 rounded-full shadow-[inset_0_0_0_1px_var(--hairline)]"
          style={{ background: `linear-gradient(to right, ${HUE_STOPS})` }}
        />
        <Slider.Thumb
          aria-label={`${label}: hue`}
          className="block size-3.5 rounded-full bg-white shadow-[0_0_0_1px_rgb(0_0_0/0.2),0_1px_3px_rgb(0_0_0/0.3)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
        />
      </Slider.Root>
      <Slider.Root
        className="relative flex h-4 touch-none items-center"
        min={0}
        max={100}
        step={1}
        value={[Math.round(col.a * 100)]}
        onValueChange={([a]) => preview({ ...col, a: (a ?? 100) / 100 })}
        onValueCommit={([a]) => commit({ ...col, a: (a ?? 100) / 100 })}
      >
        <Slider.Track
          className="checker relative h-2.5 flex-1 overflow-hidden rounded-full shadow-[inset_0_0_0_1px_var(--hairline)]"
          style={{
            backgroundImage: `linear-gradient(to right, transparent, ${oklchToHex(col)}), repeating-conic-gradient(#d4d4d8 0 25%, #fff 0 50%)`,
            backgroundSize: '100% 100%, 8px 8px',
          }}
        />
        <Slider.Thumb
          aria-label={`${label}: opacity`}
          className="block size-3.5 rounded-full bg-white shadow-[0_0_0_1px_rgb(0_0_0/0.2),0_1px_3px_rgb(0_0_0/0.3)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
        />
      </Slider.Root>

      <div className="flex items-center gap-1.5">
        <Segmented
          label="Colour format"
          size="sm"
          value={format}
          onChange={(f) => {
            setFormat(f)
            localStorage.setItem(FORMAT_KEY, f)
            setText(null)
          }}
          options={[
            { value: 'hex', label: 'Hex' },
            { value: 'oklch', label: 'OKLCH' },
          ]}
        />
        <input
          aria-label={`${label} value`}
          className="t-num h-7 min-w-0 flex-1 rounded-control bg-surface-2 px-2 text-[11.5px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus:shadow-[inset_0_0_0_1px_var(--selection)]"
          value={text ?? out}
          onChange={(e) => setText(e.target.value)}
          onFocus={(e) => e.currentTarget.select()}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur()
            if (e.key === 'Escape') setText(null)
          }}
          onBlur={(e) => {
            const v = parseColor(e.currentTarget.value)
            setText(null)
            if (v) {
              setCol(v)
              commit(v)
            }
          }}
        />
      </div>
      {!inside && (
        <p className="t-secondary -mt-1 text-[11px] text-ink-3">Outside sRGB: screens show the nearest colour.</p>
      )}

      <div className="border-t border-hairline pt-2">
        <div className="mb-1.5 flex items-center justify-between">
          <span className="t-label text-ink-3">Tokens</span>
          {project && naming === null && (
            <Button size="sm" variant="ghost" icon={I.plus} onClick={() => setNaming(`color-${colours.length + 1}`)}>
              Add as token
            </Button>
          )}
        </div>
        {naming !== null && (
          <form
            className="mb-2 flex items-center gap-1.5"
            onSubmit={(e) => {
              e.preventDefault()
              void addToken()
            }}
          >
            <span className="size-5 shrink-0 rounded-[5px]" style={{ background: out }} aria-hidden />
            <input
              ref={(el) => el?.focus()}
              aria-label="Token name"
              className="t-num h-7 min-w-0 flex-1 rounded-control bg-surface-2 px-2 text-[11.5px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus:shadow-[inset_0_0_0_1px_var(--selection)]"
              value={naming}
              onChange={(e) => {
                setNaming(e.target.value)
                setError(null)
              }}
              onKeyDown={(e) => {
                if (e.key !== 'Escape') return
                e.stopPropagation()
                setNaming(null)
              }}
            />
            <Button size="sm" variant="accent" type="submit">
              Add
            </Button>
          </form>
        )}
        {error && <p className="mb-1.5 text-[11px] text-danger">{error}</p>}
        {colours.length === 0 ? (
          <p className="t-secondary text-[11.5px] text-ink-3">No colour tokens yet.</p>
        ) : (
          <div className="flex flex-wrap gap-1.5">
            {colours.map((t) => (
              <Tip key={t.name} label={`--${t.name}`}>
                <button
                  type="button"
                  aria-label={`Use token ${t.name}`}
                  aria-pressed={t.name === token}
                  className={cx(
                    'size-6 rounded-[6px] shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--text)_14%,transparent)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]',
                    t.name === token && 'shadow-[0_0_0_2px_var(--selection)]',
                  )}
                  style={{ background: t.light }}
                  onClick={() => onCommit(`var(--${t.name})`)}
                />
              </Tip>
            ))}
          </div>
        )}
      </div>
    </div>
  )
}
