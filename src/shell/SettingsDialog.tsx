// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Settings: minimal, compact editorial layout on one calm surface (D-125, D-126).
 * No boxes-around-boxes or oversized tiles — restrained desktop proportions with Hedvig Letters
 * Serif headings, Schibsted Grotesk labels and IBM Plex Mono strictly for data and paths.
 */

import * as Dialog from '@radix-ui/react-dialog'
import * as Menu from '@radix-ui/react-dropdown-menu'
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
import { AgentMark, type AgentModel, useAgents } from './agents'

const SECTIONS: { id: SettingsSection; label: string; icon: IconType }[] = [
  { id: 'appearance', label: 'Appearance', icon: I.paint },
  { id: 'agents', label: 'Agents', icon: I.agent },
  { id: 'projects', label: 'Projects', icon: I.folder },
  { id: 'shortcuts', label: 'Shortcuts', icon: I.keyboard },
  { id: 'about', label: 'About', icon: I.info },
]

/** A flat, compact section separated by space and one quiet hairline. */
function Section({ title, action, children }: { title?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="mt-6 first:mt-0">
      {(title || action) && (
        <div className="mb-0.5 flex items-center justify-between gap-3 border-b border-hairline pb-1.5">
          {title ? (
            <h3 className="text-[11px] leading-4 font-medium tracking-[0.02em] text-ink-3">{title}</h3>
          ) : (
            <span />
          )}
          {action}
        </div>
      )}
      <div className="divide-y divide-hairline">{children}</div>
    </section>
  )
}

function Row({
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
    <div className="py-2.5">
      <div className="flex min-h-7 items-center gap-5">
        <div className="min-w-0 flex-1">
          <div className="text-[12.5px] leading-[18px] font-medium text-ink">{label}</div>
          {hint && <p className="mt-0.5 max-w-[46ch] text-[11.5px] leading-4 text-ink-3">{hint}</p>}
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

/** A small miniature Beryl window drawn in the colours of a theme and material. */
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

/** Compact, modestly sized preview tiles (like macOS Settings) rather than oversized cards. */
function Tiles<T extends string>({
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
            className="group flex w-[92px] flex-col gap-1.5 text-left outline-none"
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
            <div className="flex w-[220px] items-center gap-3">
              <Slider.Root
                className="relative flex h-5 flex-1 touch-none items-center"
                min={0}
                max={100}
                step={1}
                value={[settings.glassTransparency ?? 50]}
                onValueChange={([t]) => update((s) => ({ ...s, glassTransparency: t ?? 50 }))}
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
              <span className="t-num w-8 text-right text-[11.5px] text-ink-3">{settings.glassTransparency ?? 50}%</span>
            </div>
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
      </Section>
    </>
  )
}

const SHORTCUTS: { title: string; rows: [string, string][] }[] = [
  { title: 'Tools', rows: TOOLS.map((t): [string, string] => [t.label, t.key]) },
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
      <div className="field mb-5 flex h-8 items-center gap-2 rounded-control px-2.5">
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

      {filtered.length === 0 ? (
        <p className="py-6 text-center text-[12.5px] text-ink-3">No shortcuts match “{query}”.</p>
      ) : (
        filtered.map((g) => (
          <Section key={g.title} title={g.title}>
            {g.rows.map(([label, keys]) => (
              <div key={label} className="flex h-8 items-center justify-between">
                <span className="text-[12.5px] text-ink">{label}</span>
                <Kbd>{keys}</Kbd>
              </div>
            ))}
          </Section>
        ))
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

function Status({ on, children }: { on: boolean; children: ReactNode }) {
  return (
    <span className="flex items-center gap-1.5 text-[12px] text-ink-2">
      <span className={cx('status-dot', on && 'status-dot-on')} aria-hidden />
      {children}
    </span>
  )
}

/** Quiet inline model picker on each installed agent row. */
function InlineModelSelect({
  agentId,
  models,
  selectedId,
  onSelect,
}: {
  agentId: string
  models: AgentModel[]
  selectedId: string
  onSelect: (modelId: string) => void
}) {
  const current = models.find((m) => m.id === selectedId) ?? models[0]
  return (
    <Menu.Root>
      <Menu.Trigger asChild>
        <button
          type="button"
          onClick={(e) => e.stopPropagation()}
          className="flex h-7 max-w-[180px] items-center gap-1 rounded-control px-2 text-[12px] text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-[var(--press)] data-[state=open]:text-ink"
        >
          <span className="truncate">{current?.label}</span>
          <I.chevronDown size={12} className="shrink-0 text-ink-3" />
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content align="end" sideOffset={6} className="pop glass-pop z-[60] max-h-64 w-60 overflow-y-auto p-1">
          <Menu.RadioGroup value={current?.id ?? ''} onValueChange={onSelect}>
            {models.map((m) => (
              <Menu.RadioItem key={m.id} value={m.id} className="menu-row">
                <AgentMark id={agentId} size={14} bare />
                <span className="min-w-0 flex-1 truncate text-[12.5px]">{m.label}</span>
                <Menu.ItemIndicator>
                  <I.check size={13} className="text-accent" />
                </Menu.ItemIndicator>
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

function Agents() {
  const { list, chosen, chosenModel, modelsByAgent, modelsLoading, load, loadModels, choose, chooseModel } = useAgents()
  const [mcp, setMcp] = useState<{ url: string | null; tools: number } | null>(null)
  const [showMissing, setShowMissing] = useState(false)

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
        title="Installed agents"
        action={
          inTauri && installed.length > 0 ? (
            <button
              type="button"
              disabled={modelsLoading}
              onClick={() => void loadModels(true)}
              className="text-[11.5px] text-ink-3 transition-colors motion hover:text-ink disabled:opacity-45"
            >
              {modelsLoading ? 'Refreshing…' : 'Refresh'}
            </button>
          ) : null
        }
      >
        {installed.length > 0 ? (
          <div role="radiogroup" aria-label="Default agent" onKeyDown={radioKeys} className="divide-y divide-hairline">
            {installed.map((a) => {
              const on = a.id === chosen
              const models = modelsByAgent[a.id] ?? []
              const activeModelId =
                (on && chosenModel && models.some((m) => m.id === chosenModel) ? chosenModel : null) ??
                models.find((m) => m.default)?.id ??
                models[0]?.id ??
                ''
              return (
                <div key={a.id} className="flex items-center gap-3 py-2.5">
                  {/* biome-ignore lint/a11y/useSemanticElements: radio button inside row so the model menu stays independent */}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={on}
                    tabIndex={on ? 0 : -1}
                    onClick={() => choose(a.id)}
                    className="group flex min-w-0 flex-1 items-center gap-2.5 text-left outline-none"
                  >
                    <AgentMark id={a.id} size={26} />
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-2">
                        <span className="text-[12.5px] leading-[18px] font-medium text-ink">{a.name}</span>
                        {on && <span className="text-[11px] font-medium text-accent">Default</span>}
                      </span>
                      <span className="block truncate text-[11.5px] leading-4 text-ink-3">
                        {models.length > 0
                          ? `${models.length} ${models.length === 1 ? 'model' : 'models'}`
                          : modelsLoading
                            ? 'Checking models…'
                            : a.signIn}
                      </span>
                    </span>
                  </button>
                  {models.length > 0 && (
                    <InlineModelSelect
                      agentId={a.id}
                      models={models}
                      selectedId={activeModelId}
                      onSelect={(modelId) => chooseModel(a.id, modelId)}
                    />
                  )}
                </div>
              )
            })}
          </div>
        ) : list !== null ? (
          <p className="py-4 text-[12.5px] leading-[18px] text-ink-2">
            No supported agents found on PATH. Install Claude Code, Codex, OpenCode, Pi, Grok Build or Antigravity CLI.
          </p>
        ) : null}

        {missing.length > 0 && (
          <div className="py-2.5">
            <button
              type="button"
              onClick={() => setShowMissing((v) => !v)}
              className="flex items-center gap-1 text-[11.5px] text-ink-3 transition-colors motion hover:text-ink"
            >
              <I.chevronRight size={12} className={cx('transition-transform motion', showMissing && 'rotate-90')} />
              <span>Not installed ({missing.length})</span>
            </button>
            {showMissing && (
              <div className="mt-2 divide-y divide-hairline">
                {missing.map((a) => (
                  <div key={a.id} className="flex items-center gap-2.5 py-2">
                    <AgentMark id={a.id} size={22} dim />
                    <span className="text-[12px] text-ink-2">{a.name}</span>
                    <span className="min-w-0 flex-1 truncate text-right text-[11.5px] text-ink-3">{a.signIn}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </Section>

      <Section title="Local MCP server">
        <Row label="Status">
          <Status on={!!mcp?.url}>{mcp?.url ? 'Running' : inTauri ? 'Starting' : 'Off in preview'}</Status>
        </Row>
        {mcp?.url && (
          <Row label="Address">
            <div className="w-[230px]">
              <CopyField value={mcp.url} label="address" />
            </div>
          </Row>
        )}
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
  if (m < 60) return `${m}m`
  const h = Math.round(m / 60)
  if (h < 24) return `${h}h`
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
  const refresh = () => void backend.recent().then(setRecent)
  // biome-ignore lint/correctness/useExhaustiveDependencies: load once when the section opens
  useEffect(() => {
    if (inTauri) void commands.projectDefaultDir().then(setDir)
    refresh()
  }, [])

  const where = settings.projectDir ?? dir
  const missing = recent?.filter((r) => !r.exists) ?? []
  const shown = recent?.slice(0, 8) ?? []

  return (
    <>
      <Section title="Save location">
        <Row
          label="Default folder"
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
                    Reset
                  </Button>
                )}
              </div>
            )
          }
        />
      </Section>

      <Section
        title="Recent"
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
          <p className="py-4 text-[12.5px] text-ink-3">No projects opened yet.</p>
        ) : (
          shown.map((r) => (
            <div key={r.path} className="group flex items-center gap-3 py-2">
              <button
                type="button"
                disabled={!r.exists}
                onClick={() => {
                  setSettingsOpen(false)
                  void openProject(r.path)
                }}
                className="flex min-w-0 flex-1 items-center gap-3 text-left outline-none disabled:opacity-55"
              >
                <span className="recent-thumb home-canvas flex h-7 w-11 shrink-0 items-center justify-center overflow-hidden rounded-[5px]">
                  {r.thumb ? (
                    <img src={r.thumb} alt="" className="max-h-[80%] max-w-[84%]" />
                  ) : !r.exists ? (
                    <I.alert size={13} className="text-ink-3" />
                  ) : null}
                </span>
                <span className="min-w-0 flex-1">
                  <span
                    className={cx(
                      'block truncate text-[12.5px] leading-[18px] font-medium transition-colors motion',
                      r.exists ? 'text-ink group-hover:text-accent' : 'text-ink-3',
                    )}
                  >
                    {r.name}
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

const CREDITS: [string, string][] = [
  ['Schibsted Grotesk', 'OFL-1.1'],
  ['Hedvig Letters Serif', 'OFL-1.1'],
  ['IBM Plex Mono', 'OFL-1.1'],
  ['Hugeicons free set', 'MIT'],
  ['Coding agent marks (Glint & Ember)', 'CC0'],
  ['Lucide, Tabler, Phosphor & Simple Icons', 'ISC · MIT · CC0'],
  ['Doop, Straye, Zeron, Synara, OpenPencil, ibelick/skills', 'AGPL · MIT'],
]

function About() {
  return (
    <>
      <div className="mb-6 flex items-center gap-3">
        <img src={mark} alt="" className="size-8 shrink-0" />
        <div className="min-w-0 flex-1">
          <div className="font-display text-[19px] leading-6 text-ink">Beryl</div>
          <div className="text-[11.5px] text-ink-3">Local-first design canvas · v0.1.0 · AGPL-3.0-only</div>
        </div>
      </div>

      <Section title="Privacy">
        <Row
          label="Everything stays on this computer"
          hint="No accounts, no cloud rendering, no telemetry, and no provider keys."
        />
      </Section>

      <Section title="Credits">
        {CREDITS.map(([name, licence]) => (
          <div key={name} className="flex h-8 items-center justify-between gap-4">
            <span className="truncate text-[12.5px] text-ink">{name}</span>
            <span className="shrink-0 font-mono text-[10.5px] text-ink-3">{licence}</span>
          </div>
        ))}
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
            className="settings-nav relative flex w-[184px] shrink-0 flex-col gap-0.5 px-2 pt-4 pb-3"
          >
            <Dialog.Title className="px-2.5 pb-3 font-display text-[17px] leading-5 text-ink">Settings</Dialog.Title>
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
              <div key={section} className="settings-pane mx-auto w-full max-w-[520px] px-8 pt-7 pb-9">
                <h2 className="mb-5 font-display text-[22px] leading-7 font-normal tracking-[-0.015em] text-ink">
                  {current?.label}
                </h2>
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
