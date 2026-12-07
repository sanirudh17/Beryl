// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Settings: a tinted section list beside one quiet pane. Each section opens on a serif heading
 * and a line saying what it holds; rows put the label left and the control right (D-120).
 */

import * as Dialog from '@radix-ui/react-dialog'
import * as Slider from '@radix-ui/react-slider'
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import mark from '../../assets/brand/beryl-mark.svg'
import { type AccentPreset, type CanvasBgPreset, commands } from '../bindings'
import { backend, type RecentItem } from '../doc/backend'
import { inTauri, useSettings } from '../state/settings'
import { type SettingsSection, TOOLS, useUi } from '../state/ui'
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
    lede: 'The coding agents that design with you, each signed in as you.',
  },
  { id: 'projects', label: 'Projects', icon: I.folder, lede: 'Where your work is saved, and what you opened last.' },
  { id: 'shortcuts', label: 'Shortcuts', icon: I.keyboard, lede: 'Every key Beryl listens for.' },
  { id: 'about', label: 'About', icon: I.info, lede: 'The app, its licence and the work it builds on.' },
]

/** A titled group of rows in one soft card; `bare` leaves the children to bring their own. */
function Group({ title, children, bare }: { title?: string; children: ReactNode; bare?: boolean }) {
  return (
    <section className="mt-7 first:mt-0">
      {title && <h3 className="settings-group-title mb-2.5 px-1">{title}</h3>}
      {bare ? children : <div className="settings-card">{children}</div>}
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
    <div className="settings-row px-4 py-3.5">
      <div className="flex min-h-8 items-center gap-6">
        <div className="min-w-0 flex-1">
          <div className="text-[13px] leading-5 font-medium text-ink">{label}</div>
          {hint && <p className="mt-0.5 max-w-[50ch] text-[12.5px] leading-[18px] text-ink-2">{hint}</p>}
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

/** A tick that reads on any swatch: white on dark colours, ink on light ones. */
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

/** A miniature Beryl window, drawn in the colours of a theme and material. */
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
}: {
  label: string
  value: T
  onChange: (v: T) => void
  options: { value: T; label: string; art: ReactNode; disabled?: boolean }[]
}) {
  return (
    <div role="radiogroup" aria-label={label} onKeyDown={radioKeys} className="grid grid-cols-3 gap-3">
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
              className={cx('tile-art relative block aspect-[120/76] overflow-hidden rounded-[10px]', on && 'tile-on')}
            >
              {o.art}
              {on && (
                <span className="tile-check absolute top-1.5 right-1.5 flex size-[18px] items-center justify-center rounded-full">
                  <I.check size={11} strokeWidth={2.4} />
                </span>
              )}
            </span>
            <span
              className={cx(
                'px-0.5 text-[12.5px] leading-4 font-medium transition-colors motion',
                on ? 'text-ink' : 'text-ink-2 group-hover:text-ink',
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
      <Group title="Theme">
        <Row
          label="Colour mode"
          hint="Beryl follows Windows until you pick one."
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
          label="Material"
          hint={
            blocker
              ? GLASS_BLOCKER_NOTE[blocker]
              : 'Glass lets your desktop show through the panels, blurred. The canvas always stays solid and colour-accurate.'
          }
          below={
            <Tiles
              label="Material"
              value={settings.material}
              onChange={(material) => update((s) => ({ ...s, material }))}
              options={[
                { value: 'solid', label: 'Solid', art: <Miniature theme={theme} /> },
                { value: 'glass', label: 'Glass', art: <Miniature theme={theme} glass /> },
              ]}
            />
          }
        />
        {settings.material === 'glass' && !blocker && (
          <Row
            label="Transparency"
            hint="How much of your desktop shows through the panels. Lower is more frosted and easier to read; higher is clearer."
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
          hint={
            settings.accent.preset === 'graphite'
              ? 'Ink for buttons and tabs. Selection on the canvas stays blue so you can always see it.'
              : settings.accent.preset === 'custom' && !custom.reachable
                ? 'This hue cannot reach readable contrast in both themes, so Beryl uses the closest readable shade.'
                : `${ACCENT_LABELS[settings.accent.preset]}. Colours Beryl’s own controls, never your designs.`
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
        <Row label="Chrome tone" hint="Leans the greys of panels and the title bar slightly cool or warm.">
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
        <Row label="Background" hint="The default for new pages. Each page can override it in the inspector.">
          <div className="flex items-center gap-3">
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
    title: 'View',
    rows: [
      ['Command palette', 'Ctrl K'],
      ['Agent', 'Ctrl J'],
      ['Hide or show panels', 'Ctrl \\'],
      ['Zoom in', 'Ctrl ='],
      ['Zoom out', 'Ctrl -'],
      ['Zoom to 100%', 'Ctrl 0'],
      ['Settings', 'Ctrl ,'],
    ],
  },
]

function Shortcuts() {
  return (
    <>
      {SHORTCUTS.map((g) => (
        <Group key={g.title} title={g.title}>
          {g.rows.map(([label, keys]) => (
            <div key={label} className="settings-row flex h-11 items-center justify-between px-5">
              <span className="text-[13px] text-ink">{label}</span>
              <Kbd>{keys}</Kbd>
            </div>
          ))}
        </Group>
      ))}
    </>
  )
}

/** A value to read and copy: a path or an address, in mono, with a copy button. */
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

/** A small live dot and a word: the state of something running. */
function Status({ on, children }: { on: boolean; children: ReactNode }) {
  return (
    <span className="flex items-center gap-2 text-[12.5px] text-ink-2">
      <span className={cx('status-dot', on && 'status-dot-on')} aria-hidden />
      {children}
    </span>
  )
}

function Agents() {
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
  const installed = list?.filter((a) => a.path).length ?? 0
  return (
    <>
      <Group title="Agents on this computer" bare>
        <p className="-mt-1 mb-3 px-1 text-[12.5px] leading-[18px] text-ink-3">
          {list === null
            ? 'Looking for installed agents…'
            : `${installed} of ${list.length} installed. Each signs in with its own login; Beryl never asks for an API key.`}
        </p>
        <div
          role="radiogroup"
          aria-label="Default agent"
          onKeyDown={radioKeys}
          className="settings-card overflow-hidden"
        >
          {(list ?? []).map((a) => {
            const on = a.id === chosen
            return (
              // biome-ignore lint/a11y/useSemanticElements: a row acting as a radio; radioKeys moves it
              <button
                key={a.id}
                type="button"
                role="radio"
                aria-checked={on}
                tabIndex={on ? 0 : -1}
                disabled={!a.path}
                onClick={() => choose(a.id)}
                className="settings-row agent-row flex w-full items-center gap-3 px-4 py-3 text-left"
              >
                <AgentMark id={a.id} size={30} dim={!a.path} />
                <span className="min-w-0 flex-1">
                  <span className={cx('block text-[13px] leading-5 font-medium', a.path ? 'text-ink' : 'text-ink-2')}>
                    {a.name}
                  </span>
                  <span className="block truncate text-[12px] leading-4 text-ink-3">{a.signIn}</span>
                </span>
                {a.path ? (
                  on ? (
                    <span className="default-badge">Default</span>
                  ) : (
                    <span className="font-mono text-[11px] text-ink-3" title={a.path}>
                      {a.command}
                    </span>
                  )
                ) : (
                  <span className="text-[12px] text-ink-3">Not installed</span>
                )}
              </button>
            )
          })}
        </div>
      </Group>
      <Group title="Connect from a terminal">
        <Row
          label="Beryl’s agent server"
          hint="An agent you run yourself, or Cursor, VS Code and Zed, reaches the canvas here. It listens on this computer only, and each client gets its own access token."
        >
          <Status on={!!mcp?.url}>{mcp?.url ? 'Running' : inTauri ? 'Starting' : 'Off in preview'}</Status>
        </Row>
        {mcp?.url && (
          <Row label="Address" hint={`${mcp.tools} tools for reading and editing designs.`}>
            <div className="w-[260px]">
              <CopyField value={mcp.url} label="address" />
            </div>
          </Row>
        )}
      </Group>
    </>
  )
}

/** The last two folders of a path: enough to tell projects apart without the whole drive. */
function shortPath(path: string) {
  const sep = path.includes('\\') ? '\\' : '/'
  const parts = path.split(/[\\/]/).filter(Boolean)
  return parts.length > 2 ? `…${sep}${parts.slice(-2).join(sep)}` : path
}

function ago(ts: number) {
  const m = Math.round((Date.now() - ts) / 60000)
  if (m < 1) return 'just now'
  if (m < 60) return `${m} min ago`
  const h = Math.round(m / 60)
  if (h < 24) return `${h} h ago`
  return new Date(ts).toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
}

function Projects() {
  const { settings, update } = useSettings()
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
  const shown = recent?.slice(0, 6) ?? []
  return (
    <>
      <Group title="Storage">
        <Row
          label="Save new projects in"
          hint="Each project is one .beryl folder you can move, back up or put in Git."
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
          label="Saving"
          hint="Every change is written as you make it, and version history keeps a point to return to after each burst of work."
        >
          <Status on>Automatic</Status>
        </Row>
      </Group>
      <Group title="Recent projects" bare>
        <div className="settings-card">
          {recent?.length === 0 && (
            <div className="settings-row px-4 py-3.5 text-[12.5px] text-ink-2">No projects opened yet.</div>
          )}
          {shown.map((r) => (
            <div key={r.path} className="settings-row flex items-center gap-3 px-4 py-2.5">
              <span className="recent-thumb home-canvas flex h-9 w-14 shrink-0 items-center justify-center overflow-hidden rounded-[6px]">
                {r.thumb ? (
                  <img src={r.thumb} alt="" className="max-h-[80%] max-w-[84%]" />
                ) : !r.exists ? (
                  <I.alert size={14} className="text-ink-3" />
                ) : null}
              </span>
              <span className="min-w-0 flex-1">
                <span
                  className={cx(
                    'flex items-center gap-1.5 text-[13px] leading-5 font-medium',
                    r.exists ? 'text-ink' : 'text-ink-3',
                  )}
                >
                  <span className="truncate">{r.name}</span>
                  {r.pinned && <I.pin size={12} className="shrink-0 text-ink-3" aria-label="Pinned" />}
                </span>
                <span className="block truncate font-mono text-[11px] leading-4 text-ink-3" title={r.path}>
                  {r.exists ? shortPath(r.path) : 'Moved or deleted'}
                </span>
              </span>
              <span className="shrink-0 font-mono text-[11px] text-ink-3">{ago(r.openedAt)}</span>
            </div>
          ))}
          {recent && recent.length > shown.length && (
            <div className="settings-row px-4 py-2.5 text-[12px] text-ink-3">
              and {recent.length - shown.length} more on the home screen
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
                for (const m of missing) await backend.forgetProject(m.path)
                refresh()
              }}
            >
              Remove from list
            </Button>
          </div>
        )}
      </Group>
    </>
  )
}

const CREDITS: [string, string][] = [
  ['Schibsted Grotesk', 'The interface type. SIL Open Font License 1.1.'],
  ['Hedvig Letters Serif', 'Headings. SIL Open Font License 1.1.'],
  ['IBM Plex Mono', 'Paths, numbers, keys and code. SIL Open Font License 1.1.'],
  ['Hugeicons free set', 'The interface icons. MIT licence.'],
  ['Coding agent marks', 'Real SVG marks shared with Glint (CC0; Pi and Oh My Pi from Ember).'],
  ['Lucide, Tabler, Phosphor and Simple Icons', 'The icons and logos agents design with. ISC, MIT and CC0.'],
]

function About() {
  return (
    <>
      <div className="about-card mb-7 flex items-center gap-4 rounded-[12px] px-4 py-4">
        <img src={mark} alt="" className="size-11" />
        <div className="min-w-0 flex-1">
          <div className="font-display text-[22px] leading-7 text-ink">Beryl</div>
          <div className="text-[12.5px] text-ink-2">A local-first design canvas</div>
        </div>
        <span className="text-[12px] text-ink-3 tabular-nums">Version 0.1.0</span>
      </div>
      <Group title="Privacy">
        <Row
          label="Everything stays on this computer"
          hint="No account, no server and no telemetry. Features that reach the internet say so and can be turned off."
        />
      </Group>
      <Group title="Licence">
        <Row
          label="GNU Affero General Public License 3.0"
          hint="Beryl includes work from Doop, Straye, Zeron, Synara, OpenPencil and ibelick/skills, credited in NOTICE."
        />
      </Group>
      <Group title="Type and icons">
        {CREDITS.map(([label, hint]) => (
          <Row key={label} label={label} hint={hint} />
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
  // The highlight slides between sections, like the segmented controls.
  const nav = useRef<HTMLElement>(null)
  const thumb = useThumb(nav, '[data-on]', `${section}:${settingsOpen}`)
  const pane = useRef<HTMLDivElement>(null)
  // A new section starts at its top.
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
            // Focus the panel itself, so no ring lands on a nav item before the keyboard is used.
            e.preventDefault()
            ;(e.currentTarget as HTMLElement).focus()
          }}
          className="pop dialog glass-pop settings-dialog fixed top-1/2 left-1/2 z-50 flex h-[min(660px,calc(100vh-72px))] w-[min(940px,calc(100vw-72px))] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-dialog outline-none"
        >
          <nav
            ref={nav}
            aria-label="Settings sections"
            className="settings-nav relative flex w-[216px] shrink-0 flex-col gap-0.5 px-2.5 pt-4 pb-3"
          >
            <Dialog.Title className="px-3 pt-1 pb-4 font-display text-[20px] leading-6 text-ink">Settings</Dialog.Title>
            {thumb && (
              <span
                aria-hidden
                className="nav-on nav-thumb pointer-events-none absolute right-2.5 left-2.5 h-8 rounded-[8px]"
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
                    'relative z-[1] flex h-8 items-center gap-2.5 rounded-[8px] px-3 text-left text-[13px] transition-colors motion',
                    on ? 'font-medium text-ink' : 'text-ink-2 hover:bg-[var(--hover)] hover:text-ink',
                  )}
                >
                  <s.icon size={16} className={on ? 'text-accent' : undefined} />
                  {s.label}
                </button>
              )
            })}
          </nav>
          <div className="relative flex min-w-0 flex-1 flex-col">
            <div className="absolute top-3 right-3 z-10">
              <Dialog.Close asChild>
                <IconButton icon={I.close} label="Close settings" />
              </Dialog.Close>
            </div>
            <div ref={pane} className="min-h-0 flex-1 overflow-auto">
              <div key={section} className="settings-pane mx-auto w-full max-w-[620px] px-10 pt-9 pb-12">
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
