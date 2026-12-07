// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Settings: a tinted navigation rail beside one calm, scannable pane (D-120, D-125).
 * Hedvig Letters Serif sets the dialog and section headings; Schibsted Grotesk carries labels and
 * prose; IBM Plex Mono holds paths, model counts, hex values and key hints.
 */

import * as Dialog from '@radix-ui/react-dialog'
import * as Slider from '@radix-ui/react-slider'
import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import mark from '../../assets/brand/beryl-mark.svg'
import { type AccentPreset, type CanvasBgPreset, commands } from '../bindings'
import { backend, type RecentItem } from '../doc/backend'
import { inTauri, useSettings } from '../state/settings'
import { type SettingsSection, TOOLS, useUi } from '../state/ui'
import { useWorkspace } from '../state/workspace'
import { contrast, customAccent } from '../ui/color'
import { I, type IconType } from '../ui/icons'
import { Button, cx, IconButton, Kbd, radioKeys, Segmented, useThumb } from '../ui/kit'
import { ACCENT_LABELS, ACCENT_PRESETS, GLASS_BLOCKER_NOTE, resolveTheme } from '../ui/theme'
import { AgentMark, useAgents } from './agents'

const SECTIONS: { id: SettingsSection; label: string; icon: IconType; lede: string }[] = [
  { id: 'appearance', label: 'Appearance', icon: I.paint, lede: 'How Beryl looks around your work.' },
  {
    id: 'agents',
    label: 'Agents',
    icon: I.agent,
    lede: 'Your installed coding agents, live model catalogs, and local MCP bridge.',
  },
  { id: 'projects', label: 'Projects', icon: I.folder, lede: 'Default folder, automatic saving, and recent work.' },
  { id: 'shortcuts', label: 'Shortcuts', icon: I.keyboard, lede: 'Every key Beryl listens for.' },
  { id: 'about', label: 'About', icon: I.info, lede: 'Local-first design canvas, licence and open-source credits.' },
]

/** A titled group of rows in one soft surface; `bare` leaves children to lay out their own grid. */
function Group({
  title,
  action,
  children,
  bare,
}: {
  title?: string
  action?: ReactNode
  children: ReactNode
  bare?: boolean
}) {
  return (
    <section className="mt-7 first:mt-0">
      {(title || action) && (
        <div className="mb-2.5 flex items-center justify-between gap-3 px-1">
          {title ? <h3 className="settings-group-title">{title}</h3> : <span />}
          {action}
        </div>
      )}
      {bare ? children : <div className="settings-card overflow-hidden">{children}</div>}
    </section>
  )
}

function Row({
  label,
  hint,
  meta,
  children,
  below,
}: {
  label: string
  hint?: ReactNode
  meta?: ReactNode
  children?: ReactNode
  below?: ReactNode
}) {
  return (
    <div className="settings-row px-4 py-3.5">
      <div className="flex min-h-8 items-center gap-6">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="text-[13px] leading-5 font-medium text-ink">{label}</span>
            {meta}
          </div>
          {hint && <p className="mt-0.5 max-w-[52ch] text-[12.5px] leading-[18px] text-ink-2">{hint}</p>}
        </div>
        {children && <div className="flex shrink-0 items-center">{children}</div>}
      </div>
      {below && <div className="mt-3.5">{below}</div>}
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
        'swatch relative flex size-7 items-center justify-center rounded-full',
        on ? 'swatch-on' : 'swatch-off',
      )}
      style={{ background: colour }}
    >
      {children}
      {on && colour && (
        <I.check
          size={13}
          strokeWidth={2.2}
          className="relative"
          style={{ color: colour.startsWith('#') ? tickOn(colour) : 'var(--text)' }}
        />
      )}
    </button>
  )
}

/** A miniature Beryl window drawn in the colours of a theme and material. */
function Miniature({ theme, glass }: { theme: 'light' | 'dark' | 'split'; glass?: boolean }) {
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

function Tiles<T extends string>({
  label,
  value,
  onChange,
  options,
  cols = 3,
}: {
  label: string
  value: T
  onChange: (v: T) => void
  options: { value: T; label: string; note?: string; art: ReactNode }[]
  cols?: 2 | 3
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      onKeyDown={radioKeys}
      className={cx('grid gap-3', cols === 2 ? 'grid-cols-2' : 'grid-cols-3')}
    >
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
            className="group flex min-w-0 flex-col gap-2 text-left outline-none"
          >
            <span
              className={cx(
                'tile-art relative block overflow-hidden rounded-[10px]',
                cols === 2 ? 'aspect-[16/9]' : 'aspect-[120/76]',
                on && 'tile-on',
              )}
            >
              {o.art}
              {on && (
                <span className="tile-check absolute top-2 right-2 flex size-[18px] items-center justify-center rounded-full">
                  <I.check size={11} strokeWidth={2.4} />
                </span>
              )}
            </span>
            <span className="flex items-baseline justify-between gap-2 px-0.5">
              <span
                className={cx(
                  'text-[12.5px] leading-4 font-medium transition-colors motion',
                  on ? 'text-ink' : 'text-ink-2 group-hover:text-ink',
                )}
              >
                {o.label}
              </span>
              {o.note && <span className="text-[11px] leading-4 text-ink-3">{o.note}</span>}
            </span>
          </button>
        )
      })}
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
  const activeHex =
    settings.accent.preset === 'custom'
      ? custom[theme]
      : settings.accent.preset === 'graphite'
        ? theme === 'light'
          ? '#111315'
          : '#ededed'
        : ACCENT_PRESETS[settings.accent.preset][theme]
  const activeCanvasColour =
    settings.canvasBg.preset === 'custom'
      ? settings.canvasBg.custom
      : (CANVAS_SWATCHES.find((c) => c.id === settings.canvasBg.preset)?.colour ?? 'var(--canvas)')

  return (
    <>
      <Group title="Theme & material">
        <Row
          label="Colour mode"
          hint="Follows Windows automatically until you choose light or dark."
          below={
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
          }
        />
        <Row
          label="Window material"
          hint={
            blocker
              ? GLASS_BLOCKER_NOTE[blocker]
              : 'Glass blurs your desktop behind panels while the canvas stays solid and colour-accurate.'
          }
          below={
            <Tiles
              label="Material"
              cols={2}
              value={settings.material}
              onChange={(material) => update((s) => ({ ...s, material }))}
              options={[
                { value: 'solid', label: 'Solid', note: 'Default', art: <Miniature theme={theme} /> },
                { value: 'glass', label: 'Glass', note: 'Acrylic blur', art: <Miniature theme={theme} glass /> },
              ]}
            />
          }
        />
        {settings.material === 'glass' && !blocker && (
          <Row
            label="Glass transparency"
            meta={
              <span className="t-num rounded-[5px] bg-[var(--hover)] px-1.5 py-0.5 text-[11px] text-ink-2">
                {settings.glassTransparency ?? 50}%
              </span>
            }
            hint="Lower is more frosted and easier to read; higher lets more of your desktop through."
            below={
              <div className="flex items-center gap-4">
                <span className="t-secondary text-ink-3">Frosted</span>
                <Slider.Root
                  className="relative flex h-5 flex-1 touch-none items-center"
                  min={0}
                  max={100}
                  step={1}
                  value={[settings.glassTransparency ?? 50]}
                  onValueChange={([t]) => update((s) => ({ ...s, glassTransparency: t ?? 50 }))}
                  aria-label="Glass transparency"
                >
                  <Slider.Track className="slider-track relative h-1.5 flex-1 rounded-full">
                    <Slider.Range className="slider-range absolute h-full rounded-full" />
                  </Slider.Track>
                  <Slider.Thumb
                    aria-label="Glass transparency"
                    className="block size-[18px] rounded-full bg-white shadow-[0_0_0_1px_rgb(0_0_0/0.12),0_2px_6px_rgb(0_0_0/0.25)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
                  />
                </Slider.Root>
                <span className="t-secondary text-ink-3">Clear</span>
              </div>
            }
          />
        )}
      </Group>

      <Group title="Colour">
        <Row
          label="Accent"
          meta={
            <span className="t-num rounded-[5px] bg-[var(--hover)] px-1.5 py-0.5 text-[11px] text-ink-2">
              {ACCENT_LABELS[settings.accent.preset]} · {activeHex.toUpperCase()}
            </span>
          }
          hint={
            settings.accent.preset === 'graphite'
              ? 'Monochrome chrome. Canvas selection stays blue so outlines always read clearly.'
              : settings.accent.preset === 'custom' && !custom.reachable
                ? 'This hue cannot reach readable contrast in both themes, so Beryl uses the closest readable shade.'
                : 'Colours Beryl’s own selection, focus rings and active states, never your designs.'
          }
          below={
            settings.accent.preset === 'custom' && (
              <div className="flex items-center gap-4">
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
                    className="relative h-2.5 flex-1 rounded-full"
                    style={{
                      background: 'linear-gradient(90deg in oklch longer hue, oklch(0.6 0.15 0), oklch(0.6 0.15 359))',
                    }}
                  >
                    <Slider.Range className="absolute h-full" />
                  </Slider.Track>
                  <Slider.Thumb
                    aria-label="Accent hue"
                    className="block size-[18px] rounded-full bg-white shadow-[0_0_0_1px_rgb(0_0_0/0.12),0_2px_6px_rgb(0_0_0/0.25)] outline-none focus-visible:shadow-[0_0_0_2px_var(--selection)]"
                  />
                </Slider.Root>
                <span className="t-num w-10 text-right text-[12px] text-ink-2">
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
        <Row label="Chrome tone" hint="Subtly shifts panel and title-bar greys cooler or warmer.">
          <Segmented
            label="Chrome tone"
            value={settings.tone}
            onChange={(tone) => update((s) => ({ ...s, tone }))}
            options={[
              { value: 'neutral', label: 'Neutral' },
              { value: 'cool', label: 'Cool' },
              { value: 'warm', label: 'Warm' },
            ]}
          />
        </Row>
      </Group>

      <Group title="Canvas">
        <Row
          label="Default background"
          hint="Applied to new pages. Individual pages can override this in the inspector."
        >
          <div className="flex items-center gap-2.5">
            <div
              role="radiogroup"
              aria-label="Canvas background"
              onKeyDown={radioKeys}
              className="flex items-center gap-2"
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
            <label className="field flex h-8 items-center gap-1.5 rounded-control px-2.5">
              <span
                aria-hidden
                className="size-3 shrink-0 rounded-[3px] shadow-[inset_0_0_0_1px_var(--border)]"
                style={{ background: activeCanvasColour }}
              />
              <span className="t-num text-[12px] text-ink-3">#</span>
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
                className="t-num w-[52px] bg-transparent text-[12px] text-ink uppercase outline-none"
              />
            </label>
          </div>
        </Row>
      </Group>
    </>
  )
}

const SHORTCUTS: { title: string; grid?: boolean; rows: [string, string][] }[] = [
  { title: 'Tools', grid: true, rows: TOOLS.map((t): [string, string] => [t.label, t.key]) },
  {
    title: 'Files and projects',
    rows: [
      ['New file', 'Ctrl T'],
      ['Close file', 'Ctrl W'],
      ['Go to file 1–9', 'Ctrl 1–9'],
      ['Next file', 'Ctrl Tab'],
      ['Switch project', 'Ctrl P'],
    ],
  },
  {
    title: 'Editing',
    rows: [
      ['Undo', 'Ctrl Z'],
      ['Redo', 'Ctrl Shift Z'],
      ['Copy layer or frame', 'Ctrl C'],
      ['Cut', 'Ctrl X'],
      ['Paste', 'Ctrl V'],
      ['Delete selection', 'Del'],
    ],
  },
  {
    title: 'View',
    rows: [
      ['Command palette', 'Ctrl K'],
      ['Agent dock', 'Ctrl J'],
      ['Hide or show panels', 'Ctrl \\'],
      ['Zoom in', 'Ctrl ='],
      ['Zoom out', 'Ctrl -'],
      ['Zoom to 100%', 'Ctrl 0'],
      ['Settings', 'Ctrl ,'],
    ],
  },
]

function Shortcuts() {
  const [query, setQuery] = useState('')
  const q = query.trim().toLowerCase()
  const filtered = useMemo(() => {
    if (!q) return SHORTCUTS
    return SHORTCUTS.map((g) => ({
      ...g,
      rows: g.rows.filter(([label, keys]) => label.toLowerCase().includes(q) || keys.toLowerCase().includes(q)),
    })).filter((g) => g.rows.length > 0)
  }, [q])

  return (
    <>
      <div className="field mb-6 flex h-9 items-center gap-2 rounded-control px-3">
        <I.search size={15} className="text-ink-3" />
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Filter shortcuts…"
          aria-label="Filter shortcuts"
          className="min-w-0 flex-1 bg-transparent text-[13px] text-ink outline-none placeholder:text-ink-3"
        />
        {query && (
          <IconButton
            icon={I.close}
            label="Clear search"
            iconSize={13}
            className="size-6"
            onClick={() => setQuery('')}
          />
        )}
      </div>

      {filtered.length === 0 ? (
        <div className="settings-card px-4 py-8 text-center text-[13px] text-ink-3">No shortcuts match “{query}”.</div>
      ) : (
        filtered.map((g) => (
          <Group key={g.title} title={g.title}>
            {g.grid && !q ? (
              <div className="grid grid-cols-3">
                {g.rows.map(([label, keys], i) => (
                  <div
                    key={label}
                    className={cx(
                      'flex h-10 items-center justify-between gap-2 px-4',
                      i >= 3 && 'border-t border-hairline',
                      i % 3 !== 0 && 'border-l border-hairline',
                    )}
                  >
                    <span className="truncate text-[13px] text-ink">{label}</span>
                    <Kbd>{keys}</Kbd>
                  </div>
                ))}
              </div>
            ) : (
              g.rows.map(([label, keys]) => (
                <div key={label} className="settings-row flex h-10 items-center justify-between px-4">
                  <span className="text-[13px] text-ink">{label}</span>
                  <Kbd>{keys}</Kbd>
                </div>
              ))
            )}
          </Group>
        ))
      )}
    </>
  )
}

/** A value to read and copy: a path, URL or command, in mono, with a copy button. */
function CopyField({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const t = setTimeout(() => setCopied(false), 1400)
    return () => clearTimeout(t)
  }, [copied])
  return (
    <div className="field flex h-8 min-w-0 items-center gap-1 rounded-control pr-1 pl-2.5">
      <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-ink-2" title={value}>
        {value}
      </span>
      <IconButton
        icon={copied ? I.check : I.copy}
        label={copied ? 'Copied' : `Copy ${label}`}
        iconSize={14}
        className="size-6"
        onClick={() => {
          void navigator.clipboard.writeText(value).then(() => setCopied(true))
        }}
      />
    </div>
  )
}

function Status({ on, children }: { on: boolean; children: ReactNode }) {
  return (
    <span className="flex items-center gap-2 text-[12.5px] text-ink-2">
      <span className={cx('status-dot', on && 'status-dot-on')} aria-hidden />
      {children}
    </span>
  )
}

function Agents() {
  const { list, chosen, chosenModel, modelsByAgent, modelsLoading, load, loadModels, choose } = useAgents()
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
  const totalModels = installed.reduce((n, a) => n + (modelsByAgent[a.id]?.length ?? 0), 0)

  return (
    <>
      <Group
        title={
          list === null
            ? 'Checking installed agents…'
            : installed.length > 0
              ? `Installed on this computer · ${installed.length} of ${list.length}`
              : 'Installed on this computer'
        }
        action={
          inTauri && installed.length > 0 ? (
            <Button
              variant="ghost"
              size="sm"
              icon={I.restore}
              disabled={modelsLoading}
              onClick={() => void loadModels(true)}
            >
              {modelsLoading ? 'Probing…' : 'Refresh models'}
            </Button>
          ) : null
        }
        bare
      >
        {installed.length > 0 ? (
          <div
            role="radiogroup"
            aria-label="Default agent"
            onKeyDown={radioKeys}
            className="settings-card overflow-hidden"
          >
            {installed.map((a) => {
              const on = a.id === chosen
              const models = modelsByAgent[a.id] ?? []
              const activeModel =
                (on && chosenModel ? models.find((m) => m.id === chosenModel) : null) ??
                models.find((m) => m.default) ??
                models[0]
              return (
                // biome-ignore lint/a11y/useSemanticElements: a row acting as a radio; radioKeys moves it
                <button
                  key={a.id}
                  type="button"
                  role="radio"
                  aria-checked={on}
                  tabIndex={on ? 0 : -1}
                  onClick={() => choose(a.id)}
                  className={cx(
                    'settings-row agent-row flex w-full items-center gap-3.5 px-4 py-3.5 text-left',
                    on && 'agent-row-on',
                  )}
                >
                  <AgentMark id={a.id} size={34} />
                  <span className="min-w-0 flex-1">
                    <span className="flex items-center gap-2">
                      <span className="text-[13.5px] leading-5 font-medium text-ink">{a.name}</span>
                      <span
                        className="rounded-[5px] bg-[var(--hover)] px-1.5 py-0.5 font-mono text-[10.5px] leading-3 text-ink-3"
                        title={a.path ?? undefined}
                      >
                        {a.command}
                      </span>
                    </span>
                    <span className="mt-0.5 block truncate text-[12px] leading-4 text-ink-2">
                      {models.length > 0 ? (
                        <>
                          {activeModel?.label}
                          <span className="mx-1.5 text-ink-3">·</span>
                          <span className="font-mono text-[11px] text-ink-3">
                            {models.length} {models.length === 1 ? 'model' : 'models'}
                          </span>
                        </>
                      ) : modelsLoading ? (
                        <span className="text-ink-3">Detecting models over ACP…</span>
                      ) : (
                        <span className="text-ink-3">{a.signIn}</span>
                      )}
                    </span>
                  </span>
                  {on ? (
                    <span className="default-badge">Default</span>
                  ) : (
                    <span className="text-[12px] text-ink-3">Set default</span>
                  )}
                </button>
              )
            })}
          </div>
        ) : list !== null ? (
          <div className="settings-card px-4 py-5">
            <p className="text-[13px] font-medium text-ink">No supported coding agents found on PATH</p>
            <p className="mt-1 text-[12.5px] leading-[18px] text-ink-2">
              Install Claude Code, Codex, OpenCode, Pi, Grok Build or Antigravity CLI, sign in with its own login, and
              Beryl picks it up automatically.
            </p>
          </div>
        ) : null}
        {installed.length > 0 && (
          <p className="mt-2.5 px-1 text-[12px] leading-4 text-ink-3">
            Each agent signs in with its own subscription; Beryl never asks for provider keys.
            {totalModels > 0 && (
              <>
                {' '}
                <span className="font-mono">{totalModels}</span> live models available in the dock picker.
              </>
            )}
          </p>
        )}
      </Group>

      {missing.length > 0 && (
        <Group title="Not installed" bare>
          <div className="grid grid-cols-2 gap-2.5">
            {missing.map((a) => (
              <div key={a.id} className="settings-card flex items-center gap-3 px-3.5 py-3 opacity-85">
                <AgentMark id={a.id} size={28} dim />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span className="truncate text-[13px] leading-4 font-medium text-ink-2">{a.name}</span>
                    <span className="font-mono text-[10.5px] text-ink-3">{a.command}</span>
                  </div>
                  <p className="mt-0.5 truncate text-[11.5px] leading-4 text-ink-3" title={a.signIn}>
                    {a.signIn}
                  </p>
                </div>
              </div>
            ))}
          </div>
        </Group>
      )}

      <Group title="Local MCP server">
        <Row
          label="Canvas bridge"
          meta={
            mcp?.url ? (
              <span className="t-num rounded-[5px] bg-[var(--hover)] px-1.5 py-0.5 text-[11px] text-ink-2">
                {mcp.tools} tools · localhost
              </span>
            ) : null
          }
          hint="Reach this canvas from Claude Code, Codex, Cursor, VS Code or Zed in your own terminal. Per-client tokens stay on this computer."
        >
          <Status on={!!mcp?.url}>{mcp?.url ? 'Running' : inTauri ? 'Starting' : 'Off in preview'}</Status>
        </Row>
        {mcp?.url && (
          <>
            <Row label="Endpoint">
              <div className="w-[270px]">
                <CopyField value={mcp.url} label="endpoint URL" />
              </div>
            </Row>
            <Row label="Stdio bridge" hint="For clients that connect over stdio instead of HTTP.">
              <div className="w-[270px]">
                <CopyField value="beryl mcp --client claude-code" label="stdio command" />
              </div>
            </Row>
          </>
        )}
      </Group>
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

function Projects() {
  const { settings, update } = useSettings()
  const setSettingsOpen = useUi((s) => s.setSettingsOpen)
  const openProject = useWorkspace((s) => s.openProject)
  const pinProject = useWorkspace((s) => s.pin)
  const forgetProject = useWorkspace((s) => s.forget)
  const [dir, setDir] = useState<string | null>(null)
  const [recent, setRecent] = useState<RecentItem[] | null>(null)
  const [filter, setFilter] = useState<'all' | 'pinned' | 'missing'>('all')
  const refresh = () => void backend.recent().then(setRecent)
  // biome-ignore lint/correctness/useExhaustiveDependencies: load once when the section opens
  useEffect(() => {
    if (inTauri) void commands.projectDefaultDir().then(setDir)
    refresh()
  }, [])

  const where = settings.projectDir ?? dir
  const pinnedCount = recent?.filter((r) => r.pinned && r.exists).length ?? 0
  const missing = recent?.filter((r) => !r.exists) ?? []
  const filtered = (recent ?? []).filter((r) => {
    if (filter === 'pinned') return r.pinned && r.exists
    if (filter === 'missing') return !r.exists
    return true
  })
  const shown = filtered.slice(0, 8)

  return (
    <>
      <Group title="Storage">
        <Row
          label="Default folder"
          hint="Every project is one portable .beryl folder you can back up, sync or put in Git."
          below={
            where && (
              <div className="flex items-center gap-2">
                <div className="min-w-0 flex-1">
                  <CopyField value={where} label="folder path" />
                </div>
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
                {settings.projectDir && (
                  <Button variant="ghost" size="sm" onClick={() => update((s) => ({ ...s, projectDir: null }))}>
                    Use default
                  </Button>
                )}
              </div>
            )
          }
        />
        <Row
          label="Automatic saving"
          meta={
            recent ? (
              <span className="t-num rounded-[5px] bg-[var(--hover)] px-1.5 py-0.5 text-[11px] text-ink-2">
                {recent.length} recent · {pinnedCount} pinned
              </span>
            ) : null
          }
          hint="Every op writes straight to the project’s SQLite file, with automatic version checkpoints."
        >
          <Status on>Active</Status>
        </Row>
      </Group>

      <Group
        title="Recent projects"
        action={
          recent && recent.length > 0 ? (
            <Segmented
              label="Filter projects"
              size="sm"
              value={filter}
              onChange={setFilter}
              options={[
                { value: 'all', label: 'All' },
                { value: 'pinned', label: 'Pinned' },
                ...(missing.length > 0 ? [{ value: 'missing' as const, label: `Missing (${missing.length})` }] : []),
              ]}
            />
          ) : null
        }
        bare
      >
        <div className="settings-card overflow-hidden">
          {shown.length === 0 ? (
            <div className="px-4 py-6 text-center text-[12.5px] text-ink-3">
              {filter === 'pinned'
                ? 'No pinned projects yet.'
                : filter === 'missing'
                  ? 'All recent project folders are in place.'
                  : 'No projects opened yet.'}
            </div>
          ) : (
            shown.map((r) => (
              <div key={r.path} className="settings-row group flex items-center gap-3.5 px-4 py-3">
                <span className="recent-thumb home-canvas flex h-11 w-[68px] shrink-0 items-center justify-center overflow-hidden rounded-[7px]">
                  {r.thumb ? (
                    <img src={r.thumb} alt="" className="max-h-[82%] max-w-[86%]" />
                  ) : !r.exists ? (
                    <I.alert size={15} className="text-ink-3" />
                  ) : (
                    <span className="h-5 w-7 rounded-[3px] bg-[var(--surface)] shadow-[0_0_0_1px_var(--hairline)]" />
                  )}
                </span>
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span
                      className={cx('truncate text-[13px] leading-5 font-medium', r.exists ? 'text-ink' : 'text-ink-3')}
                    >
                      {r.name}
                    </span>
                    {r.pinned && r.exists && <I.pin size={12} className="shrink-0 text-accent" aria-label="Pinned" />}
                  </div>
                  <div className="flex items-center gap-2 font-mono text-[11px] leading-4 text-ink-3">
                    <span className="truncate" title={r.path}>
                      {r.exists ? shortPath(r.path) : 'Moved or deleted'}
                    </span>
                    <span aria-hidden>·</span>
                    <span className="shrink-0">{ago(r.openedAt)}</span>
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  {r.exists ? (
                    <>
                      <IconButton
                        icon={r.pinned ? I.unpin : I.pin}
                        label={r.pinned ? `Unpin ${r.name}` : `Pin ${r.name}`}
                        iconSize={14}
                        className="size-7 opacity-70 hover:opacity-100"
                        onClick={() => void pinProject(r.path, !r.pinned).then(refresh)}
                      />
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => {
                          setSettingsOpen(false)
                          void openProject(r.path)
                        }}
                      >
                        Open
                      </Button>
                    </>
                  ) : (
                    <Button variant="ghost" size="sm" onClick={() => void forgetProject(r.path).then(refresh)}>
                      Remove
                    </Button>
                  )}
                </div>
              </div>
            ))
          )}
          {filtered.length > shown.length && (
            <div className="settings-row px-4 py-2.5 text-[12px] text-ink-3">
              and {filtered.length - shown.length} more on the home screen
            </div>
          )}
        </div>
        {missing.length > 0 && (
          <div className="mt-3 flex items-center gap-3 px-1">
            <p className="flex-1 text-[12.5px] text-ink-2">
              {missing.length} {missing.length === 1 ? 'project has' : 'projects have'} moved or been deleted.
            </p>
            <Button
              variant="secondary"
              size="sm"
              onClick={async () => {
                for (const m of missing) await forgetProject(m.path)
                refresh()
              }}
            >
              Remove all missing
            </Button>
          </div>
        )}
      </Group>
    </>
  )
}

const CREDITS: [string, string, string][] = [
  ['Schibsted Grotesk', 'Interface typography', 'OFL-1.1'],
  ['Hedvig Letters Serif', 'Display headings', 'OFL-1.1'],
  ['IBM Plex Mono', 'Paths, values, keys & code', 'OFL-1.1'],
  ['Hugeicons free set', 'Chrome stroke icons', 'MIT'],
  ['Coding agent marks', 'Shared with Glint & Ember', 'CC0'],
  ['Lucide, Tabler, Phosphor & Simple Icons', 'Bundled design asset libraries', 'ISC / MIT / CC0'],
  ['Doop, Straye, Zeron, Synara, OpenPencil, ibelick/skills', 'Open-source craft credited in NOTICE', 'AGPL / MIT'],
]

function About() {
  return (
    <>
      <div className="about-card mb-7 flex items-center gap-4 rounded-[14px] px-5 py-4">
        <img src={mark} alt="" className="size-11 shrink-0" />
        <div className="min-w-0 flex-1">
          <div className="font-display text-[24px] leading-7 text-ink">Beryl</div>
          <div className="mt-0.5 text-[12.5px] text-ink-2">
            Local-first design canvas for you and your coding agents
          </div>
        </div>
        <div className="flex flex-col items-end gap-1">
          <span className="t-num rounded-[6px] bg-[var(--surface)] px-2 py-0.5 text-[11.5px] font-medium text-ink shadow-[0_0_0_1px_var(--hairline)]">
            v0.1.0
          </span>
          <span className="font-mono text-[10.5px] text-ink-3">AGPL-3.0-only</span>
        </div>
      </div>

      <Group title="Commitments" bare>
        <div className="settings-card grid grid-cols-3 divide-x divide-hairline overflow-hidden">
          {[
            ['Local-first', 'Projects live in plain .beryl folders on your disk.'],
            ['No accounts', 'Zero telemetry, zero cloud renderers, zero sign-up.'],
            ['Your own logins', 'Agents use their cached sessions; never provider keys.'],
          ].map(([title, body]) => (
            <div key={title} className="px-4 py-3.5">
              <div className="text-[13px] leading-5 font-medium text-ink">{title}</div>
              <p className="mt-1 text-[12px] leading-[17px] text-ink-2">{body}</p>
            </div>
          ))}
        </div>
      </Group>

      <Group title="Type, icons & open source">
        {CREDITS.map(([name, role, licence]) => (
          <div key={name} className="settings-row flex items-center gap-4 px-4 py-3">
            <div className="min-w-0 flex-1">
              <div className="text-[13px] leading-5 font-medium text-ink">{name}</div>
              <div className="text-[12px] leading-4 text-ink-2">{role}</div>
            </div>
            <span className="shrink-0 font-mono text-[11px] text-ink-3">{licence}</span>
          </div>
        ))}
      </Group>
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
  const agentsList = useAgents((s) => s.list)
  const installedAgents = agentsList?.filter((a) => a.path).length ?? null
  const recentCount = useWorkspace((s) => s.recent.length)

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
          className="pop dialog glass-pop settings-dialog fixed top-1/2 left-1/2 z-50 flex h-[min(680px,calc(100vh-64px))] w-[min(960px,calc(100vw-64px))] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-dialog outline-none"
        >
          <nav
            ref={nav}
            aria-label="Settings sections"
            className="settings-nav relative flex w-[224px] shrink-0 flex-col px-2.5 pt-4 pb-3"
          >
            <Dialog.Title className="px-3 pt-1 pb-4 font-display text-[21px] leading-6 text-ink">Settings</Dialog.Title>
            {thumb && (
              <span
                aria-hidden
                className="nav-on nav-thumb pointer-events-none absolute right-2.5 left-2.5 h-8 rounded-[8px]"
                data-still={!thumb.slide || undefined}
                style={{ transform: `translateY(${thumb.y}px)`, top: 0 }}
              />
            )}
            <div className="flex flex-col gap-0.5">
              {SECTIONS.map((s) => {
                const on = section === s.id
                const badge =
                  s.id === 'agents' && installedAgents !== null && agentsList
                    ? `${installedAgents}/${agentsList.length}`
                    : s.id === 'projects' && recentCount > 0
                      ? String(recentCount)
                      : null
                return (
                  <button
                    key={s.id}
                    type="button"
                    aria-current={on ? 'page' : undefined}
                    data-on={on || undefined}
                    onClick={() => setSection(s.id)}
                    className={cx(
                      'relative z-[1] flex h-8 items-center gap-2.5 rounded-[8px] px-3 text-left text-[13px] transition-colors motion',
                      on ? 'font-medium text-ink' : 'text-ink-2 hover:bg-[var(--hover)] hover:text-ink',
                    )}
                  >
                    <s.icon size={16} className={on ? 'text-accent' : undefined} />
                    <span className="flex-1 truncate">{s.label}</span>
                    {badge && (
                      <span className={cx('t-num text-[11px]', on ? 'text-accent' : 'text-ink-3')}>{badge}</span>
                    )}
                  </button>
                )
              })}
            </div>
            <div className="flex-1" />
            <div className="mt-4 flex items-center gap-2 border-t border-hairline px-3 pt-3 text-ink-3">
              <img src={mark} alt="" className="size-4 opacity-80" />
              <span className="font-mono text-[11px]">v0.1.0</span>
              <span className="flex-1" />
              <span className="font-mono text-[10.5px]">Local</span>
            </div>
          </nav>
          <div className="relative flex min-w-0 flex-1 flex-col">
            <div className="absolute top-3.5 right-3.5 z-10">
              <Dialog.Close asChild>
                <IconButton icon={I.close} label="Close settings" />
              </Dialog.Close>
            </div>
            <div ref={pane} className="min-h-0 flex-1 overflow-auto">
              <div key={section} className="settings-pane mx-auto w-full max-w-[640px] px-10 pt-9 pb-12">
                <h2 className="font-display text-[30px] leading-9 font-normal tracking-[-0.01em] text-ink">
                  {current?.label}
                </h2>
                <p className="mt-1 mb-7 text-[13px] text-ink-2">{current?.lede}</p>
                {section === 'appearance' && <Appearance />}
                {section === 'shortcuts' && <Shortcuts />}
                {section === 'about' && <About />}
                {section === 'agents' && <Agents />}
                {section === 'projects' && <Projects />}
              </div>
            </div>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
