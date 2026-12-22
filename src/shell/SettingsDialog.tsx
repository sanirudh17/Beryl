// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Settings: calm, compact desktop proportions with soft rounded groups (D-126, D-127).
 * Small, disciplined Hedvig Letters Serif headings, Schibsted Grotesk labels, IBM Plex Mono for
 * paths/values, single-column shortcuts, and a clean Beryl-only About view.
 */

import * as Dialog from '@radix-ui/react-dialog'
import * as Menu from '@radix-ui/react-dropdown-menu'
import * as Slider from '@radix-ui/react-slider'
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
// The app icon itself (Lens open, D-191), so About and the welcome match the taskbar.
import mark from '../../assets/brand/beryl-app-icon.png'
import { type AccentPreset, type AcpSupport, type CanvasBgPreset, commands } from '../bindings'
import { backend, type RecentItem } from '../doc/backend'
import { useHomePrefs } from '../state/homePrefs'
import { ACTIONS, type Action, chord, FIXED, refused, takenBy, useKeys } from '../state/keys'
import { inTauri, useSettings } from '../state/settings'
import { type SettingsSection, useUi } from '../state/ui'
import { useWorkspace } from '../state/workspace'
import { contrast, customAccent } from '../ui/color'
import { I, type IconType } from '../ui/icons'
import { Button, cx, IconButton, Kbd, radioKeys, Segmented, useThumb } from '../ui/kit'
import { ACCENT_LABELS, ACCENT_PRESETS, GLASS_BLOCKER_NOTE, resolveTheme } from '../ui/theme'
import { AgentMark, useAgents } from './agents'
import { useBackups } from './Backups'
import { ConnectPanel } from './ConnectPanel'
import { LibrarySettings } from './LibrarySettings'
import { reportUpdate } from './updateNotify'

const SECTIONS: { id: SettingsSection; label: string; icon: IconType }[] = [
  { id: 'appearance', label: 'Appearance', icon: I.paint },
  { id: 'agents', label: 'Agents', icon: I.agent },
  { id: 'connect', label: 'Connect AI', icon: I.plug },
  { id: 'library', label: 'Library', icon: I.library },
  { id: 'projects', label: 'Projects', icon: I.folder },
  { id: 'shortcuts', label: 'Shortcuts', icon: I.keyboard },
  { id: 'about', label: 'About', icon: I.info },
]

/** A soft rounded container with subtle hairline definition — never nested. */
export function Section({ title, action, children }: { title?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="mt-5 first:mt-0">
      {(title || action) && (
        <div className="mb-2 flex items-center justify-between gap-3 px-1">
          {title ? <h3 className="text-[11.5px] leading-4 font-medium text-ink-3">{title}</h3> : <span />}
          {action}
        </div>
      )}
      <div className="settings-card divide-y divide-hairline overflow-hidden">{children}</div>
    </section>
  )
}

export function Row({
  label,
  hint,
  children,
  below,
}: {
  label: string
  hint?: ReactNode
  children?: ReactNode
  below?: ReactNode
}) {
  return (
    <div className="px-3.5 py-2.5">
      <div className="flex min-h-7 items-center gap-5">
        <div className="min-w-0 flex-1">
          <div className="text-[12.5px] leading-[18px] font-medium text-ink">{label}</div>
          {hint && <p className="mt-0.5 max-w-[44ch] text-[11.5px] leading-4 text-ink-3">{hint}</p>}
        </div>
        {children && <div className="flex shrink-0 items-center">{children}</div>}
      </div>
      {below && <div className="mt-2.5">{below}</div>}
    </div>
  )
}

const CANVAS_SWATCHES: { id: CanvasBgPreset; label: string; colour?: string }[] = [
  { id: 'default', label: 'Match theme' },
  { id: 'lightGrey', label: 'Light grey', colour: '#e6e7e9' },
  { id: 'white', label: 'White', colour: '#ffffff' },
  { id: 'dark', label: 'Dark', colour: '#1c1c1c' },
  { id: 'black', label: 'Black', colour: '#000000' },
]

function tickOn(hex: string) {
  return contrast(hex, '#ffffff') >= contrast(hex, '#111315') ? '#ffffff' : '#111315'
}

function Swatch({
  colour,
  label,
  on,
  onClick,
  children,
}: {
  colour?: string
  label: string
  on: boolean
  onClick: () => void
  children?: ReactNode
}) {
  return (
    // biome-ignore lint/a11y/useSemanticElements: a styled radio button; radioKeys gives it arrow-key movement
    <button
      type="button"
      role="radio"
      aria-checked={on}
      tabIndex={on ? 0 : -1}
      aria-label={label}
      title={label}
      onClick={onClick}
      className={cx(
        'swatch relative flex size-5 items-center justify-center rounded-full',
        on ? 'swatch-on' : 'swatch-off',
      )}
      style={{ background: colour }}
    >
      {children}
      {on && colour && (
        <I.check
          size={10}
          strokeWidth={2.5}
          className="relative"
          style={{ color: colour.startsWith('#') ? tickOn(colour) : 'var(--text)' }}
        />
      )}
    </button>
  )
}

/** A compact miniature Beryl window drawn in the colours of a theme and material. */
export function Miniature({ theme, glass }: { theme: 'light' | 'dark' | 'split'; glass?: boolean }) {
  const pal = (t: 'light' | 'dark') =>
    t === 'light'
      ? { win: '#eef0f2', panel: '#ffffff', canvas: '#f4f5f6', line: '#e2e5e8', ink: '#c9ced4' }
      : { win: '#0a0a0a', panel: '#171717', canvas: '#101010', line: '#262626', ink: '#3a3a3a' }
  const draw = (t: 'light' | 'dark', clip?: string) => {
    const p = pal(t)
    return (
      <g clipPath={clip}>
        <rect width="120" height="76" fill={glass ? 'url(#mini-glass)' : p.win} />
        {glass && <rect width="120" height="76" fill={t === 'light' ? '#fff' : '#000'} opacity={0.35} />}
        <rect x="5" y="12" width="26" height="59" rx="4" fill={glass ? 'transparent' : p.panel} stroke={p.line} />
        <rect x="9" y="18" width="14" height="3" rx="1.5" fill={p.ink} />
        <rect x="9" y="25" width="18" height="3" rx="1.5" fill={p.ink} opacity={0.6} />
        <rect x="35" y="12" width="56" height="59" rx="4" fill={p.canvas} stroke={p.line} />
        <rect x="47" y="26" width="32" height="22" rx="2.5" fill={p.panel} stroke={p.line} />
        <rect x="95" y="12" width="20" height="59" rx="4" fill={glass ? 'transparent' : p.panel} stroke={p.line} />
        <circle cx="9" cy="6" r="1.6" fill={p.ink} />
        <circle cx="14" cy="6" r="1.6" fill={p.ink} />
      </g>
    )
  }
  return (
    <svg viewBox="0 0 120 76" className="block h-full w-full" aria-hidden>
      <defs>
        <linearGradient id="mini-glass" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#f0a35e" />
          <stop offset="0.5" stopColor="#b86bd6" />
          <stop offset="1" stopColor="#4f7fe0" />
        </linearGradient>
        <clipPath id="mini-left">
          <rect width="60" height="76" />
        </clipPath>
        <clipPath id="mini-right">
          <rect x="60" width="60" height="76" />
        </clipPath>
      </defs>
      {theme === 'split' ? (
        <>
          {draw('light', 'url(#mini-left)')}
          {draw('dark', 'url(#mini-right)')}
        </>
      ) : (
        draw(theme)
      )}
    </svg>
  )
}

export function Tiles<T extends string>({
  label,
  value,
  onChange,
  options,
}: {
  label: string
  value: T
  onChange: (v: T) => void
  options: { value: T; label: string; art: ReactNode }[]
}) {
  return (
    <div role="radiogroup" aria-label={label} onKeyDown={radioKeys} className="flex flex-wrap gap-2.5">
      {options.map((o) => {
        const on = o.value === value
        return (
          // biome-ignore lint/a11y/useSemanticElements: a picture tile acting as a radio; radioKeys moves it
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={on}
            aria-label={o.label}
            tabIndex={on ? 0 : -1}
            onClick={() => onChange(o.value)}
            className="group flex w-[96px] flex-col gap-1.5 text-left outline-none"
          >
            <span
              className={cx(
                'tile-art relative block aspect-[120/76] w-full overflow-hidden rounded-[7px]',
                on && 'tile-on',
              )}
            >
              {o.art}
              {on && (
                <span className="tile-check absolute top-1 right-1 flex size-3.5 items-center justify-center rounded-full">
                  <I.check size={9} strokeWidth={2.6} />
                </span>
              )}
            </span>
            <span
              className={cx(
                'px-0.5 text-[11.5px] leading-3.5 font-medium transition-colors motion',
                on ? 'text-ink' : 'text-ink-3 group-hover:text-ink',
              )}
            >
              {o.label}
            </span>
          </button>
        )
      })}
    </div>
  )
}

/**
 * Glass transparency (D-203). While dragging, nothing in React re-renders: the slider keeps its own
 * value, the percentage is written directly, and only `--glass-t` changes, once a frame (every
 * other theme variable stays put; changing them all restyled the whole app at each step).
 * Letting go, or a key press, applies the full appearance and saves once.
 */
function GlassSlider({ saved, onCommit }: { saved: number; onCommit: (t: number) => void }) {
  const label = useRef<HTMLSpanElement>(null)
  const frame = useRef(0)
  const preview = (t: number) => {
    if (label.current) label.current.textContent = `${t}%`
    cancelAnimationFrame(frame.current)
    frame.current = requestAnimationFrame(() =>
      document.documentElement.style.setProperty('--glass-t', String(Math.min(100, Math.max(0, t)) / 100)),
    )
  }
  return (
    <div className="flex w-[210px] items-center gap-3">
      <Slider.Root
        // A new saved value (from here or elsewhere) resets the slider to it.
        key={saved}
        className="relative flex h-5 flex-1 touch-none items-center"
        min={0}
        max={100}
        step={1}
        defaultValue={[saved]}
        onValueChange={([t]) => preview(t ?? saved)}
        onValueCommit={([t]) => {
          cancelAnimationFrame(frame.current)
          onCommit(t ?? saved)
        }}
        aria-label="Glass transparency"
      >
        <Slider.Track className="slider-track relative h-1 flex-1 rounded-full">
          <Slider.Range className="slider-range absolute h-full rounded-full" />
        </Slider.Track>
        <Slider.Thumb
          aria-label="Glass transparency"
          className="block size-3.5 rounded-full bg-white shadow-[0_0_0_1px_rgb(0_0_0/0.16),0_1px_3px_rgb(0_0_0/0.25)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
        />
      </Slider.Root>
      <span ref={label} className="t-num w-8 text-right text-[11.5px] text-ink-3">
        {saved}%
      </span>
    </div>
  )
}

function Appearance() {
  const { settings, env, update } = useSettings()
  const theme = resolveTheme(settings, env)
  const blocker = env?.glassBlocker ?? null
  const custom = customAccent(settings.accent.customHue ?? 255)
  const presets = Object.keys(ACCENT_PRESETS) as (keyof typeof ACCENT_PRESETS)[]
  const setAccent = (preset: AccentPreset) => update((s) => ({ ...s, accent: { ...s.accent, preset } }))

  return (
    <>
      <Section title="Theme & material">
        <Row label="Colour mode">
          <Tiles
            label="Theme"
            value={settings.theme}
            onChange={(t) => update((s) => ({ ...s, theme: t }))}
            options={[
              { value: 'light', label: 'Light', art: <Miniature theme="light" /> },
              { value: 'dark', label: 'Dark', art: <Miniature theme="dark" /> },
              { value: 'system', label: 'Match Windows', art: <Miniature theme="split" /> },
            ]}
          />
        </Row>
        <Row label="Material" hint={blocker ? GLASS_BLOCKER_NOTE[blocker] : undefined}>
          <Tiles
            label="Material"
            value={settings.material}
            onChange={(material) => update((s) => ({ ...s, material }))}
            options={[
              { value: 'solid', label: 'Solid', art: <Miniature theme={theme} /> },
              { value: 'glass', label: 'Glass', art: <Miniature theme={theme} glass /> },
            ]}
          />
        </Row>
        {settings.material === 'glass' && !blocker && (
          <Row label="Transparency">
            <GlassSlider
              saved={settings.glassTransparency ?? 50}
              onCommit={(t) => update((s) => ({ ...s, glassTransparency: t }))}
            />
          </Row>
        )}
      </Section>

      <Section title="Colour">
        <Row
          label="Accent"
          hint={
            settings.accent.preset === 'custom' && !custom.reachable
              ? 'Closest readable shade for contrast.'
              : ACCENT_LABELS[settings.accent.preset]
          }
          below={
            settings.accent.preset === 'custom' && (
              <div className="flex items-center gap-3">
                <Slider.Root
                  className="relative flex h-5 flex-1 touch-none items-center"
                  min={0}
                  max={359}
                  step={1}
                  value={[Math.round(settings.accent.customHue ?? 255)]}
                  onValueChange={([h]) => update((s) => ({ ...s, accent: { preset: 'custom', customHue: h ?? 255 } }))}
                  aria-label="Accent hue"
                >
                  <Slider.Track
                    className="relative h-2 flex-1 rounded-full"
                    style={{
                      background: 'linear-gradient(90deg in oklch longer hue, oklch(0.6 0.15 0), oklch(0.6 0.15 359))',
                    }}
                  >
                    <Slider.Range className="absolute h-full" />
                  </Slider.Track>
                  <Slider.Thumb
                    aria-label="Accent hue"
                    className="block size-3.5 rounded-full bg-white shadow-[0_0_0_1px_rgb(0_0_0/0.16),0_1px_3px_rgb(0_0_0/0.25)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
                  />
                </Slider.Root>
                <span className="t-num w-8 text-right text-[11.5px] text-ink-3">
                  {Math.round(settings.accent.customHue ?? 255)}°
                </span>
              </div>
            )
          }
        >
          <div role="radiogroup" aria-label="Accent" onKeyDown={radioKeys} className="flex items-center gap-2">
            {presets.map((p) => (
              <Swatch
                key={p}
                colour={ACCENT_PRESETS[p][theme]}
                label={ACCENT_LABELS[p]}
                on={settings.accent.preset === p}
                onClick={() => setAccent(p)}
              />
            ))}
            <Swatch
              colour={theme === 'light' ? '#111315' : '#ededed'}
              label="Graphite"
              on={settings.accent.preset === 'graphite'}
              onClick={() => setAccent('graphite')}
            />
            <Swatch
              label="Custom"
              on={settings.accent.preset === 'custom'}
              onClick={() => setAccent('custom')}
              colour={settings.accent.preset === 'custom' ? custom[theme] : undefined}
            >
              {settings.accent.preset !== 'custom' && (
                <span
                  aria-hidden
                  className="absolute inset-0 rounded-full"
                  style={{
                    background:
                      'conic-gradient(from 0deg in oklch longer hue, oklch(0.62 0.15 0), oklch(0.62 0.15 359))',
                  }}
                />
              )}
            </Swatch>
          </div>
        </Row>
        <Row label="Chrome tone">
          <Segmented
            label="Chrome tone"
            size="sm"
            value={settings.tone}
            onChange={(tone) => update((s) => ({ ...s, tone }))}
            options={[
              { value: 'neutral', label: 'Neutral' },
              { value: 'cool', label: 'Cool' },
              { value: 'warm', label: 'Warm' },
            ]}
          />
        </Row>
      </Section>

      <Section title="Home">
        <HomeGreetingRow />
      </Section>

      <Section title="Canvas">
        <Row label="Default background">
          <div className="flex items-center gap-2.5">
            <div
              role="radiogroup"
              aria-label="Canvas background"
              onKeyDown={radioKeys}
              className="flex items-center gap-1.5"
            >
              {CANVAS_SWATCHES.map((c) => (
                <Swatch
                  key={c.id}
                  colour={c.colour ?? 'var(--canvas)'}
                  label={c.label}
                  on={settings.canvasBg.preset === c.id}
                  onClick={() => update((s) => ({ ...s, canvasBg: { ...s.canvasBg, preset: c.id } }))}
                />
              ))}
            </div>
            <label className="field flex h-7 items-center gap-1 rounded-control px-2">
              <span className="t-num text-[11.5px] text-ink-3">#</span>
              <input
                aria-label="Custom canvas colour"
                defaultValue={settings.canvasBg.custom.replace('#', '')}
                maxLength={6}
                spellCheck={false}
                onChange={(e) => {
                  const v = e.target.value.trim()
                  if (/^[0-9a-f]{6}$/i.test(v))
                    update((s) => ({ ...s, canvasBg: { preset: 'custom', custom: `#${v}` } }))
                }}
                className="t-num w-[46px] bg-transparent text-[11.5px] text-ink uppercase outline-none"
              />
            </label>
          </div>
        </Row>
        <Row
          label="Two-finger scroll"
          hint="Zoom keeps what is under the pointer in place: swipe up to zoom out, down to zoom in. A pinch always zooms; a sideways swipe always pans."
        >
          <Segmented
            label="Two-finger scroll"
            size="sm"
            value={settings.scrollZooms ? 'zoom' : 'pan'}
            onChange={(v) => update((s) => ({ ...s, scrollZooms: v === 'zoom' }))}
            options={[
              { value: 'zoom', label: 'Zoom' },
              { value: 'pan', label: 'Pan' },
            ]}
          />
        </Row>
        <Row
          label="Tools"
          hint="At the bottom, the tools sit under the middle of the canvas beside the zoom controls. On a narrow canvas they stand on its left edge."
        >
          <Segmented
            label="Tools"
            size="sm"
            value={settings.panels.tools}
            onChange={(tools) => update((s) => ({ ...s, panels: { ...s.panels, tools } }))}
            options={[
              { value: 'bottom', label: 'Bottom' },
              { value: 'left', label: 'Left' },
            ]}
          />
        </Row>
        <Row label="Canvas" hint="Full screen runs the canvas to the window's edges, with the panels floating over it.">
          <Segmented
            label="Canvas"
            size="sm"
            value={settings.panels.canvas}
            onChange={(canvas) => update((s) => ({ ...s, panels: { ...s.panels, canvas } }))}
            options={[
              { value: 'framed', label: 'Framed' },
              { value: 'full', label: 'Full screen' },
            ]}
          />
        </Row>
      </Section>
    </>
  )
}

/** One shortcut: click its keys, press new ones. Keys another action has are only taken when asked. */
function ShortcutRow({ a }: { a: Action }) {
  const custom = useKeys((s) => s.custom[a.id])
  const { bind, reset } = useKeys.getState()
  const keys = custom ?? a.keys
  const [listening, setListening] = useState(false)
  const [note, setNote] = useState<{ text: string; keys?: string } | null>(null)
  const button = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (!listening) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Tab' && !e.ctrlKey && !e.altKey) return setListening(false)
      e.preventDefault()
      e.stopImmediatePropagation()
      const k = chord(e)
      if (!k) return
      if (k === 'Esc') return setListening(false)
      setListening(false)
      if (k === 'Backspace' || k === 'Del') return bind(a.id, '')
      const why = refused(k, a)
      const other = takenBy(k, a.id)
      if (why) setNote({ text: why })
      else if (other) setNote({ text: `${k} is ${other.label}`, keys: k })
      else bind(a.id, k)
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [listening, a, bind])
  return (
    <div data-shortcut={a.id} className="group px-3.5">
      <div className="flex h-9 items-center gap-1.5">
        <span className="min-w-0 flex-1 truncate text-[12.5px] text-ink">{a.label}</span>
        {custom !== undefined && !listening && (
          <IconButton
            icon={I.restore}
            label={`Back to ${a.keys}`}
            iconSize={13}
            className="size-6"
            onClick={() => {
              setNote(null)
              reset(a.id)
            }}
          />
        )}
        <button
          ref={button}
          type="button"
          data-key-capture={listening || undefined}
          aria-label={listening ? `Press new keys for ${a.label}` : `${a.label}: ${keys || 'no keys'}. Change`}
          onClick={() => {
            setNote(null)
            button.current?.focus()
            setListening(true)
          }}
          onBlur={() => setListening(false)}
          className={cx(
            'flex h-7 min-w-9 items-center justify-center rounded-[8px] px-1.5 transition-colors motion',
            listening
              ? 'bg-surface-2 shadow-[inset_0_0_0_1px_var(--selection)]'
              : 'group-hover:shadow-[inset_0_0_0_1px_var(--hairline)] hover:bg-[var(--hover)]',
          )}
        >
          {listening ? (
            <span className="px-1 text-[11.5px] text-ink-2">Press keys</span>
          ) : keys ? (
            <Kbd plain>{keys}</Kbd>
          ) : (
            <span className="px-1 text-[11.5px] text-ink-3">None</span>
          )}
        </button>
      </div>
      {note && (
        <div role="status" className="flex min-h-7 items-center justify-end gap-2 pb-2 text-[11.5px] text-ink-2">
          <span>{note.text}</span>
          {note.keys && (
            <Button
              size="sm"
              onClick={() => {
                bind(a.id, note.keys ?? '')
                setNote(null)
              }}
            >
              Use here instead
            </Button>
          )}
        </div>
      )}
    </div>
  )
}

function Shortcuts() {
  const [query, setQuery] = useState('')
  const custom = useKeys((s) => s.custom)
  const q = query.trim().toLowerCase()
  const has = (...s: string[]) => !q || s.some((x) => x.toLowerCase().includes(q))
  const groups = ACTIONS.map((g) => ({
    ...g,
    rows: g.rows.filter((a) => has(a.label, custom[a.id] ?? a.keys)),
  })).filter((g) => g.rows.length > 0)
  const fixed = FIXED.rows.filter(([label, keys]) => has(label, keys))

  return (
    <>
      <div className="mb-5 flex items-center gap-2">
        <div className="field flex h-8 min-w-0 flex-1 items-center gap-2 rounded-control px-2.5">
          <I.search size={14} className="text-ink-3" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search shortcuts…"
            aria-label="Search shortcuts"
            className="min-w-0 flex-1 bg-transparent text-[12.5px] text-ink outline-none placeholder:text-ink-3"
          />
          {query && (
            <IconButton
              icon={I.close}
              label="Clear search"
              iconSize={12}
              className="size-5"
              onClick={() => setQuery('')}
            />
          )}
        </div>
        {Object.keys(custom).length > 0 && (
          <Button variant="ghost" onClick={() => useKeys.getState().reset()}>
            Reset all
          </Button>
        )}
      </div>

      {groups.length > 0 && (
        <p className="mb-4 px-1 text-[12.5px] text-ink-2">To change a shortcut, click its keys, then press new ones.</p>
      )}
      {groups.length === 0 && fixed.length === 0 && (
        <div className="settings-card px-4 py-6 text-center text-[12.5px] text-ink-3">
          No shortcuts match “{query}”.
        </div>
      )}
      {groups.map((g) => (
        <Section key={g.title} title={g.title}>
          {g.rows.map((a) => (
            <ShortcutRow key={a.id} a={a} />
          ))}
        </Section>
      ))}
      {fixed.length > 0 && (
        <Section title={FIXED.title}>
          {fixed.map(([label, keys]) => (
            <div key={label} className="flex h-9 items-center justify-between px-3.5">
              <span className="text-[12.5px] text-ink">{label}</span>
              <span className="text-[12px] text-ink-2">{keys}</span>
            </div>
          ))}
        </Section>
      )}
    </>
  )
}

function CopyField({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const t = setTimeout(() => setCopied(false), 1400)
    return () => clearTimeout(t)
  }, [copied])
  return (
    <div className="field flex h-7 min-w-0 items-center gap-1 rounded-control pr-0.5 pl-2">
      <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-ink-2" title={value}>
        {value}
      </span>
      <IconButton
        icon={copied ? I.check : I.copy}
        label={copied ? 'Copied' : `Copy ${label}`}
        iconSize={13}
        className="size-6"
        onClick={() => {
          void navigator.clipboard.writeText(value).then(() => setCopied(true))
        }}
      />
    </div>
  )
}

/**
 * How each installed agent connects (BUILD §6): ACP by default. Claude Code, Codex and Pi speak
 * ACP through an adapter from the ACP Registry, installed only when the user confirms; until then
 * they run in Direct mode.
 */
function AgentProtocols({ agents }: { agents: { id: string; name: string }[] }) {
  const [support, setSupport] = useState<AcpSupport[] | null>(null)
  const [confirming, setConfirming] = useState<string | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<{ id: string; text: string } | null>(null)
  const refresh = () => {
    if (inTauri) void commands.acpSupport().then(setSupport)
  }
  useEffect(refresh, [])
  if (!inTauri || !support || agents.length === 0) return null
  const install = async (id: string) => {
    setConfirming(null)
    setBusy(id)
    setError(null)
    try {
      await commands.acpInstall(id)
    } catch (e) {
      setError({ id, text: String(e) })
    }
    setBusy(null)
    refresh()
  }
  return (
    <Section title="Connection">
      <div className="divide-y divide-hairline">
        {agents.map((a) => {
          const s = support.find((x) => x.agentId === a.id)
          if (!s) return null
          const acp = s.native || !!s.installed
          return (
            <div key={a.id} className="px-4 py-2.5">
              <div className="flex min-h-8 items-center gap-3">
                <AgentMark id={a.id} size={20} bare />
                <span className="min-w-0 flex-1 truncate text-[12.5px] text-ink">{a.name}</span>
                {acp ? (
                  <span className="text-[11.5px] text-ink-2">ACP{s.installed ? ` · adapter ${s.installed}` : ''}</span>
                ) : busy === a.id ? (
                  <span className="text-[11.5px] text-ink-3">Installing…</span>
                ) : confirming !== a.id ? (
                  <>
                    <span className="text-[11.5px] text-ink-3">Direct</span>
                    <Button size="sm" onClick={() => setConfirming(a.id)}>
                      Use ACP
                    </Button>
                  </>
                ) : null}
              </div>
              {confirming === a.id && s.adapter && (
                <div className="mt-1.5 flex items-center gap-2 rounded-[9px] bg-surface-2 px-3 py-2 shadow-[inset_0_0_0_1px_var(--hairline)]">
                  <p className="min-w-0 flex-1 text-[11.5px] leading-4 text-ink-2">
                    Downloads <span className="font-mono text-ink">{s.adapter}</span> from npm, the version the ACP
                    Registry names, into Beryl’s data folder. It signs in with your existing {a.name} login.
                  </p>
                  <Button size="sm" onClick={() => setConfirming(null)}>
                    Cancel
                  </Button>
                  <Button size="sm" variant="ink" onClick={() => void install(a.id)}>
                    Install
                  </Button>
                </div>
              )}
              {error?.id === a.id && <p className="mt-1 text-[11.5px] text-ink-2">Could not install: {error.text}</p>}
            </div>
          )
        })}
      </div>
    </Section>
  )
}

function Agents() {
  const { settings, update } = useSettings()
  const { list, chosen, load, choose } = useAgents()
  const [mcp, setMcp] = useState<{ url: string | null; tools: number } | null>(null)

  useEffect(() => {
    void load()
    if (!inTauri) return
    let live = true
    const poll = () =>
      commands.mcpInfo().then((m) => {
        if (!live) return
        setMcp(m)
        if (!m.url) setTimeout(poll, 800)
      })
    void poll()
    return () => {
      live = false
    }
  }, [load])

  const installed = (list ?? []).filter((a) => a.path)
  const missing = (list ?? []).filter((a) => !a.path)

  return (
    <>
      <Section
        title="Your agents"
        action={
          missing.length > 0 ? (
            <Menu.Root>
              <Menu.Trigger asChild>
                <button
                  type="button"
                  className="flex items-center gap-1 text-[11.5px] text-ink-2 transition-colors motion hover:text-ink"
                >
                  <span>Other agents</span>
                  <I.chevronDown size={12} className="text-ink-3" />
                </button>
              </Menu.Trigger>
              <Menu.Portal>
                <Menu.Content align="end" sideOffset={6} className="pop glass-pop z-[60] w-64 p-1.5">
                  <Menu.Label className="menu-label">Not installed on this computer</Menu.Label>
                  {missing.map((a) => (
                    <div key={a.id} className="flex items-center gap-2.5 rounded-[7px] px-2 py-1.5">
                      <AgentMark id={a.id} size={22} dim />
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-[12px] font-medium text-ink-2">{a.name}</div>
                        <div className="truncate text-[11px] text-ink-3">{a.signIn}</div>
                      </div>
                    </div>
                  ))}
                </Menu.Content>
              </Menu.Portal>
            </Menu.Root>
          ) : null
        }
      >
        {installed.length > 0 ? (
          <div role="radiogroup" aria-label="Default agent" onKeyDown={radioKeys} className="divide-y divide-hairline">
            {installed.map((a) => {
              const on = a.id === chosen
              return (
                // biome-ignore lint/a11y/useSemanticElements: styled radio row with arrow-key support
                <button
                  key={a.id}
                  type="button"
                  role="radio"
                  aria-checked={on}
                  tabIndex={on ? 0 : -1}
                  onClick={() => choose(a.id)}
                  className={cx(
                    'group flex h-12 w-full items-center gap-3 px-4 text-left outline-none transition-colors motion hover:bg-[var(--hover)]',
                    on && 'agent-row-on',
                  )}
                >
                  <AgentMark id={a.id} size={28} />
                  <span className="min-w-0 flex-1 truncate text-[13px] font-medium text-ink">{a.name}</span>
                  {on ? (
                    <span className="flex shrink-0 items-center gap-1.5 text-[11.5px] font-medium text-accent">
                      <span className="size-1.5 rounded-full bg-accent" aria-hidden />
                      Default
                    </span>
                  ) : (
                    <span className="shrink-0 text-[11.5px] text-ink-3 transition-colors motion group-hover:text-ink-2">
                      Installed
                    </span>
                  )}
                </button>
              )
            })}
          </div>
        ) : list !== null ? (
          <div className="px-4 py-4 text-[12.5px] leading-[18px] text-ink-2">
            No supported agents found on PATH. Install Claude Code, Codex, OpenCode, Pi, Grok Build or Antigravity CLI.
          </div>
        ) : null}
      </Section>

      <AgentProtocols agents={installed} />

      <Section title="Permissions">
        <Row
          label="Agents may"
          hint={
            settings.libraryWithoutAsking
              ? 'Full access: every agent adds, replaces and deletes, changes code and runs the dev server without asking.'
              : 'Each step outside the canvas asks first. A dock chat in Full access never asks.'
          }
        >
          <Segmented
            label="Agents may"
            size="sm"
            value={settings.libraryWithoutAsking ? 'full' : 'ask'}
            onChange={(v) => update((s) => ({ ...s, libraryWithoutAsking: v === 'full' }))}
            options={[
              { value: 'ask', label: 'Ask first' },
              { value: 'full', label: 'Full access' },
            ]}
          />
        </Row>
        <Row label="Work in drafts" hint="Agents change a copy of the page. You compare it, then apply or discard it.">
          <Segmented
            label="Work in drafts"
            size="sm"
            value={settings.agentDrafts ? 'always' : 'asked'}
            onChange={(v) => update((s) => ({ ...s, agentDrafts: v === 'always' }))}
            options={[
              { value: 'asked', label: 'When asked' },
              { value: 'always', label: 'Always' },
            ]}
          />
        </Row>
      </Section>

      <Section title="Parallel work">
        <Row
          label="Agents at once"
          hint="How many agent turns run together, from chats and the task board. More wait their turn."
        >
          <Segmented
            label="Agents at once"
            size="sm"
            value={String(settings.agentLimit || 4)}
            onChange={(v) => update((s) => ({ ...s, agentLimit: Number(v) }))}
            options={['1', '2', '4', '6', '8'].map((v) => ({ value: v, label: v }))}
          />
        </Row>
      </Section>

      <Section
        title="Local MCP server"
        action={
          <span className="flex items-center gap-1.5 text-[11.5px] text-ink-2">
            <span className={cx('status-dot', !!mcp?.url && 'status-dot-on')} aria-hidden />
            {mcp?.url ? 'Running' : inTauri ? 'Starting' : 'Off in preview'}
          </span>
        }
      >
        {mcp?.url ? (
          <>
            <Row label="HTTP endpoint">
              <div className="w-[228px]">
                <CopyField value={mcp.url} label="endpoint" />
              </div>
            </Row>
            <Row label="Stdio bridge">
              <div className="w-[228px]">
                <CopyField value="beryl mcp --client claude-code" label="command" />
              </div>
            </Row>
          </>
        ) : (
          <Row label="Canvas bridge" hint="Listens on 127.0.0.1 only when the desktop app is running." />
        )}
        <Row
          label="Online asset search"
          hint="Allow Iconify, svgl and Openverse lookups and web page import (no accounts or keys)."
        >
          <Segmented
            label="Online asset search"
            size="sm"
            value={settings.onlineAssets ? 'on' : 'off'}
            onChange={(v) => update((s) => ({ ...s, onlineAssets: v === 'on' }))}
            options={[
              { value: 'on', label: 'On' },
              { value: 'off', label: 'Off' },
            ]}
          />
        </Row>
        <Row
          label="Measure websites"
          hint="Taste boards may open a site in a hidden window to read its styles. Agents can do it only when this is on."
        >
          <Segmented
            label="Measure websites"
            size="sm"
            value={settings.measureSites ? 'on' : 'off'}
            onChange={(v) => update((s) => ({ ...s, measureSites: v === 'on' }))}
            options={[
              { value: 'on', label: 'On' },
              { value: 'off', label: 'Ask' },
            ]}
          />
        </Row>
      </Section>
    </>
  )
}

function shortPath(path: string) {
  const sep = path.includes('\\') ? '\\' : '/'
  const parts = path.split(/[\\/]/).filter(Boolean)
  return parts.length > 2 ? `…${sep}${parts.slice(-2).join(sep)}` : path
}

function ago(ts: number) {
  const m = Math.round((Date.now() - ts) / 60000)
  if (m < 1) return 'just now'
  if (m < 60) return `${m}m ago`
  const h = Math.round(m / 60)
  if (h < 24) return `${h}h ago`
  return new Date(ts).toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
}

/**
 * Backups (D-204): automatic copies only if chosen (never by default), the list of backups to
 * restore from, and a way to clear the automatic copies earlier builds made every day.
 */
function BackupSettings() {
  const auto = useSettings((s) => s.settings.autoBackup ?? 'never')
  const update = useSettings((s) => s.update)
  const [autos, setAutos] = useState(0)
  const [confirm, setConfirm] = useState(false)
  const count = () => {
    if (inTauri)
      void commands
        .backupList()
        .then((r) => setAutos(r.filter((b) => b.kind === 'auto').length))
        .catch(() => {})
  }
  useEffect(count, [])
  return (
    <Section title="Backups">
      <Row
        label="Automatic backups"
        hint="Copies a project when you open it. On Never, back up from a project's menu; deleting a project always backs it up first."
      >
        <Segmented
          size="sm"
          label="Automatic backups"
          value={auto}
          onChange={(v) => update((s) => ({ ...s, autoBackup: v }))}
          options={[
            { value: 'never', label: 'Never' },
            { value: 'daily', label: 'Daily' },
            { value: 'weekly', label: 'Weekly' },
          ]}
        />
      </Row>
      <Row label="Saved backups" hint="Bring back a deleted project, or a project as it was.">
        <Button
          variant="secondary"
          size="sm"
          onClick={() => {
            useUi.getState().setSettingsOpen(false)
            useBackups.getState().show()
          }}
        >
          Open backups…
        </Button>
      </Row>
      {autos > 0 && (
        <Row
          label="Automatic copies"
          hint={`${autos} made automatically. Your saved copies and deleted projects stay.`}
        >
          <Button
            variant="ghost"
            className={confirm ? 'text-danger hover:text-danger' : undefined}
            size="sm"
            onClick={async () => {
              if (!confirm) {
                setConfirm(true)
                return
              }
              setConfirm(false)
              await commands.backupClearAuto().catch(() => null)
              count()
            }}
            onBlur={() => setConfirm(false)}
          >
            {confirm ? `Delete ${autos}` : 'Delete…'}
          </Button>
        </Row>
      )}
    </Section>
  )
}

function Projects() {
  const { settings, update } = useSettings()
  const setSettingsOpen = useUi((s) => s.setSettingsOpen)
  const openProject = useWorkspace((s) => s.openProject)
  const pinProject = useWorkspace((s) => s.pin)
  const forgetProject = useWorkspace((s) => s.forget)
  const [dir, setDir] = useState<string | null>(null)
  const [recent, setRecent] = useState<RecentItem[] | null>(null)
  const refresh = () => void backend.recent().then(setRecent)
  // biome-ignore lint/correctness/useExhaustiveDependencies: load once when the section opens
  useEffect(() => {
    if (inTauri) void commands.projectDefaultDir().then(setDir)
    refresh()
  }, [])

  const where = settings.projectDir ?? dir
  const missing = recent?.filter((r) => !r.exists) ?? []
  const shown = recent?.slice(0, 3) ?? []

  return (
    <>
      <Section title="Storage">
        <div className="px-3.5 py-3">
          <div className="flex items-center justify-between gap-4">
            <div className="min-w-0">
              <div className="text-[12.5px] leading-[18px] font-medium text-ink">Default folder</div>
              <p className="mt-0.5 text-[11.5px] leading-4 text-ink-3">New .beryl projects are saved here.</p>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              {settings.projectDir && (
                <Button variant="ghost" size="sm" onClick={() => update((s) => ({ ...s, projectDir: null }))}>
                  Reset
                </Button>
              )}
              <Button
                variant="secondary"
                size="sm"
                onClick={async () => {
                  const picked = await backend.pickFolder()
                  if (picked) update((s) => ({ ...s, projectDir: picked }))
                }}
              >
                Change…
              </Button>
            </div>
          </div>
          {where && (
            <div className="mt-2.5">
              <CopyField value={where} label="folder path" />
            </div>
          )}
        </div>
      </Section>

      <BackupSettings />

      <Section
        title="Recent projects"
        action={
          missing.length > 0 ? (
            <button
              type="button"
              onClick={async () => {
                for (const m of missing) await forgetProject(m.path)
                refresh()
              }}
              className="text-[11.5px] text-ink-3 transition-colors motion hover:text-ink"
            >
              Remove missing ({missing.length})
            </button>
          ) : null
        }
      >
        {shown.length === 0 ? (
          <div className="px-3.5 py-5 text-center text-[12.5px] text-ink-3">No projects opened yet.</div>
        ) : (
          shown.map((r) => (
            <div
              key={r.path}
              className="group flex items-center gap-3 px-3.5 py-2.5 transition-colors motion hover:bg-[var(--hover)]"
            >
              <button
                type="button"
                disabled={!r.exists}
                onClick={() => {
                  setSettingsOpen(false)
                  void openProject(r.path)
                }}
                className="flex min-w-0 flex-1 items-center gap-3 text-left outline-none disabled:opacity-55"
              >
                <span className="recent-thumb home-canvas flex h-8 w-12 shrink-0 items-center justify-center overflow-hidden rounded-[6px]">
                  {r.thumb ? (
                    <img src={r.thumb} alt="" className="max-h-[80%] max-w-[84%]" />
                  ) : !r.exists ? (
                    <I.alert size={13} className="text-ink-3" />
                  ) : (
                    <span className="h-3.5 w-5 rounded-[2px] bg-[var(--surface)] shadow-[0_0_0_1px_var(--hairline)]" />
                  )}
                </span>
                <span className="min-w-0 flex-1">
                  <span
                    className={cx(
                      'flex items-center gap-1.5 text-[12.5px] leading-[18px] font-medium',
                      r.exists ? 'text-ink' : 'text-ink-3',
                    )}
                  >
                    <span className="truncate">{r.name}</span>
                    {r.pinned && r.exists && <I.pin size={11} className="shrink-0 text-accent" aria-label="Pinned" />}
                  </span>
                  <span className="block truncate font-mono text-[10.5px] leading-3.5 text-ink-3" title={r.path}>
                    {r.exists ? shortPath(r.path) : 'Moved or deleted'}
                  </span>
                </span>
              </button>
              {r.exists ? (
                <div className="flex shrink-0 items-center gap-1.5">
                  <span className="font-mono text-[10.5px] text-ink-3">{ago(r.openedAt)}</span>
                  <IconButton
                    icon={r.pinned ? I.unpin : I.pin}
                    label={r.pinned ? `Unpin ${r.name}` : `Pin ${r.name}`}
                    iconSize={13}
                    className={cx(
                      'size-6 transition-opacity motion',
                      r.pinned
                        ? 'text-accent opacity-100'
                        : 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100',
                    )}
                    onClick={() => void pinProject(r.path, !r.pinned).then(refresh)}
                  />
                </div>
              ) : (
                <Button variant="ghost" size="sm" onClick={() => void forgetProject(r.path).then(refresh)}>
                  Remove
                </Button>
              )}
            </div>
          ))
        )}
      </Section>
    </>
  )
}

function About() {
  return (
    <div className="flex flex-col items-center px-4 pt-10 pb-6 text-center">
      <img src={mark} alt="" className="size-[72px] drop-shadow-[0_6px_18px_rgb(0_0_0/0.28)]" draggable={false} />
      <div className="mt-4 font-display text-[24px] leading-7 text-ink">Beryl</div>
      <p className="mt-1.5 max-w-[34ch] text-[12.5px] leading-[18px] text-ink-2">
        A local-first desktop design canvas where you and your coding agents design together.
      </p>
      <div className="settings-card mt-6 grid w-full max-w-[360px] grid-cols-3 divide-x divide-hairline overflow-hidden">
        {[
          ['Version', String(import.meta.env.VITE_APP_VERSION ?? '')],
          ['Licence', 'AGPL-3.0'],
          ['Storage', 'Local only'],
        ].map(([k, v]) => (
          <div key={k} className="px-3 py-2.5">
            <div className="text-[10.5px] text-ink-3">{k}</div>
            <div className="mt-0.5 font-mono text-[11.5px] font-medium text-ink">{v}</div>
          </div>
        ))}
      </div>
      <Updates />
      <p className="mt-5 text-[11.5px] text-ink-3">No accounts · No telemetry · No cloud rendering</p>
    </div>
  )
}

/** Home's greeting (0.4.0): All projects is titled by the time of day, or plainly. */
function HomeGreetingRow() {
  const { greeting, set } = useHomePrefs()
  return (
    <Row label="Title">
      <Segmented
        label="Home title"
        size="sm"
        value={greeting ? 'greeting' : 'plain'}
        onChange={(v) => set({ greeting: v === 'greeting' })}
        options={[
          { value: 'greeting', label: 'Good morning' },
          { value: 'plain', label: 'All projects' },
        ]}
      />
    </Row>
  )
}

/** Checks GitHub Releases for a newer Beryl on request; what it finds shows the update card too (D-240). */
function Updates() {
  type State =
    | { kind: 'idle' }
    | { kind: 'busy'; text: string }
    | { kind: 'latest' }
    | { kind: 'found'; version: string }
    | { kind: 'error'; text: string }
  const [state, setState] = useState<State>({ kind: 'idle' })
  if (!inTauri) return null
  const check = async () => {
    setState({ kind: 'busy', text: 'Checking…' })
    try {
      const r = await commands.updateCheck()
      setState(r.available ? { kind: 'found', version: r.available } : { kind: 'latest' })
      reportUpdate(r)
    } catch (e) {
      setState({ kind: 'error', text: String(e) })
    }
  }
  const install = async () => {
    setState({ kind: 'busy', text: 'Downloading the update…' })
    try {
      await commands.updateInstall()
    } catch (e) {
      setState({ kind: 'error', text: String(e) })
    }
  }
  return (
    <div className="mt-5 flex min-h-8 flex-col items-center gap-2" aria-live="polite">
      {state.kind === 'found' ? (
        <Button variant="ink" size="sm" icon={I.export} onClick={() => void install()}>
          {`Install Beryl ${state.version}`}
        </Button>
      ) : (
        <Button variant="secondary" size="sm" disabled={state.kind === 'busy'} onClick={() => void check()}>
          {state.kind === 'busy' ? state.text : 'Check for updates'}
        </Button>
      )}
      {state.kind === 'latest' && <p className="text-[11.5px] text-ink-3">Beryl is up to date.</p>}
      {state.kind === 'found' && (
        <p className="text-[11.5px] text-ink-3">Beryl closes to install it, then opens again.</p>
      )}
      {state.kind === 'error' && <p className="max-w-[44ch] text-[11.5px] text-ink-2">{state.text}</p>}
    </div>
  )
}

/**
 * AI apps running on their own (Claude Code in a terminal, Cursor, Zed…) that use Beryl's canvas
 * through its MCP server (BUILD §6, External MCP clients).
 */
function Connect() {
  return (
    <>
      <p className="mb-4 max-w-[60ch] px-1 text-[12px] leading-[18px] text-ink-2">
        Let AI apps you run yourself work on Beryl's canvas. Each gets its own key, kept by Beryl, and a dot that turns
        green while it is working. They act on the project in front, or the one they name.
      </p>
      <Section title="AI apps">
        <ConnectPanel />
      </Section>
    </>
  )
}

export function SettingsDialog() {
  const {
    settingsOpen,
    setSettingsOpen,
    settingsSection: section,
    setSettingsSection: setSection,
  } = useUi(
    useShallow((s) => ({
      settingsOpen: s.settingsOpen,
      setSettingsOpen: s.setSettingsOpen,
      settingsSection: s.settingsSection,
      setSettingsSection: s.setSettingsSection,
    })),
  )

  const nav = useRef<HTMLElement>(null)
  const thumb = useThumb(nav, '[data-on]', `${section}:${settingsOpen}`)
  const pane = useRef<HTMLDivElement>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: scroll resets when the section changes
  useLayoutEffect(() => {
    pane.current?.scrollTo({ top: 0 })
  }, [section])
  const current = SECTIONS.find((s) => s.id === section)

  return (
    <Dialog.Root open={settingsOpen} onOpenChange={setSettingsOpen}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.32)]" />
        <Dialog.Content
          aria-describedby={undefined}
          onOpenAutoFocus={(e) => {
            e.preventDefault()
            ;(e.currentTarget as HTMLElement).focus()
          }}
          className="pop dialog glass-pop settings-dialog fixed top-1/2 left-1/2 z-50 flex h-[min(560px,calc(100vh-64px))] w-[min(780px,calc(100vw-64px))] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-dialog outline-none"
        >
          <nav
            ref={nav}
            aria-label="Settings sections"
            className="settings-nav relative flex w-[180px] shrink-0 flex-col gap-0.5 px-2 pt-4 pb-3"
          >
            <Dialog.Title className="px-2.5 pb-3 font-display text-[16px] leading-5 text-ink">Settings</Dialog.Title>
            {thumb && (
              <span
                aria-hidden
                className="nav-on nav-thumb pointer-events-none absolute right-2 left-2 h-[30px] rounded-[7px]"
                data-still={!thumb.slide || undefined}
                style={{ transform: `translateY(${thumb.y}px)`, top: 0 }}
              />
            )}
            {SECTIONS.map((s) => {
              const on = section === s.id
              return (
                <button
                  key={s.id}
                  type="button"
                  aria-current={on ? 'page' : undefined}
                  data-on={on || undefined}
                  onClick={() => setSection(s.id)}
                  className={cx(
                    'relative z-[1] flex h-[30px] items-center gap-2 rounded-[7px] px-2.5 text-left text-[12.5px] transition-colors motion',
                    on ? 'font-medium text-ink' : 'text-ink-2 hover:bg-[var(--hover)] hover:text-ink',
                  )}
                >
                  <s.icon size={15} className={on ? 'text-accent' : undefined} />
                  {s.label}
                </button>
              )
            })}
          </nav>
          <div className="relative flex min-w-0 flex-1 flex-col">
            <div className="absolute top-3 right-3 z-10">
              <Dialog.Close asChild>
                <IconButton icon={I.close} label="Close settings" iconSize={15} className="size-7" />
              </Dialog.Close>
            </div>
            <div ref={pane} className="min-h-0 flex-1 overflow-auto">
              <div key={section} className="settings-pane mx-auto w-full max-w-[520px] px-8 pt-6 pb-8">
                <h2 className="mb-4 font-display text-[18px] leading-6 font-normal tracking-[-0.01em] text-ink">
                  {current?.label}
                </h2>
                {section === 'appearance' && <Appearance />}
                {section === 'shortcuts' && <Shortcuts />}
                {section === 'about' && <About />}
                {section === 'agents' && <Agents />}
                {section === 'connect' && <Connect />}
                {section === 'projects' && <Projects />}
                {section === 'library' && <LibrarySettings />}
              </div>
            </div>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
