// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Left island Assets tab: native Design Kits & Patterns browser (Keyline/Frost UI, Apple HIG,
 * shadcn/HeroUI/ui-sdk, OpenUI/OpenDashboards, AI Canvas, Agentation handoff) plus Beryl's
 * curated offline Backgrounds library. One click inserts into the selected frame or creates a
 * cleanly sized frame on the canvas.
 */

import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { type BackgroundItem, commands, type DesignKit, type DesignPatternMeta, type RepoComponent } from '../bindings'
import { zoomToIds } from '../canvas/commands'
import { layerDocument } from '../canvas/render'
import { useSel } from '../canvas/selection'
import { type Component, componentsApi } from '../design/components'
import { changeDesign, useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { toBox } from '../doc/types'
import { inTauri, useSettings } from '../state/settings'
import { I } from '../ui/icons'
import { cx, radioKeys, Segmented } from '../ui/kit'
import { resolveTheme } from '../ui/theme'
import { placeComponent } from './ComponentPanel'

const PREVIEW_KITS: DesignKit[] = [
  {
    id: 'keyline-frost',
    name: 'Keyline & Frost UI',
    category: 'surfaces',
    summary: '1 px specular keylines, frosted translucent layers, and dark rim highlights.',
    inspiration: 'Keyline & Frost UI',
    rules: [],
    patternIds: ['frost-glass-nav', 'frost-bento-card'],
  },
  {
    id: 'openui-dashboards',
    name: 'OpenUI & OpenDashboards',
    category: 'data',
    summary: 'Operational KPI strips, pure-SVG area charts, and dense tabular analytics.',
    inspiration: 'OpenUI & OpenDashboards',
    rules: [],
    patternIds: ['openui-kpi-strip', 'openui-area-chart-card', 'openui-data-table'],
  },
]

const PREVIEW_PATTERNS: DesignPatternMeta[] = [
  {
    id: 'frost-glass-nav',
    kitId: 'keyline-frost',
    name: 'Frost Keyline Navbar',
    category: 'surfaces',
    summary: 'Floating 1 px specular-keyline frosted navigation bar.',
    defaultWidth: 960,
    defaultHeight: 72,
    tags: ['nav', 'frost', 'glass'],
  },
  {
    id: 'openui-kpi-strip',
    kitId: 'openui-dashboards',
    name: 'OpenDashboards KPI Strip',
    category: 'data',
    summary: '3-up KPI metric strip with tabular deltas and inline SVG sparklines.',
    defaultWidth: 920,
    defaultHeight: 168,
    tags: ['kpi', 'dashboard', 'sparkline'],
  },
]

const PREVIEW_GROUNDS: BackgroundItem[] = [
  {
    id: 'studio-fog',
    name: 'Studio Fog',
    mood: 'calm',
    theme: 'light',
    palette: ['#F7F8FA', '#EBF0F7', '#FFFFFF'],
    textColor: '#111315',
    css: 'radial-gradient(120% 80% at 15% 10%, rgba(226, 236, 250, 0.72) 0%, rgba(247, 248, 250, 0) 60%), linear-gradient(180deg, #F9FAFB 0%, #F1F3F6 100%)',
  },
  {
    id: 'obsidian-bloom',
    name: 'Obsidian Bloom',
    mood: 'dark',
    theme: 'dark',
    palette: ['#0B0D12', '#131926', '#22304D'],
    textColor: '#F3F4F6',
    css: 'radial-gradient(100% 70% at 20% 0%, rgba(56, 102, 184, 0.24) 0%, rgba(11, 13, 18, 0) 60%), linear-gradient(180deg, #0D1017 0%, #090B10 100%)',
  },
]

function nextFrameOrigin(): { x: number; y: number } {
  const { nodes, children } = useDoc.getState()
  const frames = (children.get('') ?? []).map((id) => nodes.get(id)).filter((n) => n?.frame)
  if (frames.length === 0) return { x: 80, y: 80 }
  let maxRight = Number.NEGATIVE_INFINITY
  let minTop = Number.POSITIVE_INFINITY
  for (const f of frames) {
    const b = toBox(f?.frame)
    maxRight = Math.max(maxRight, b.x + b.w)
    minTop = Math.min(minTop, b.y)
  }
  return { x: Math.round(maxRight + 96), y: Math.round(minTop) }
}

function activeFrameId(): string | null {
  const sel = useSel.getState().ids[0]
  if (!sel) return null
  const n = useDoc.getState().nodes.get(sel)
  if (!n) return null
  return n.frame ? n.id : (n.root ?? null)
}

export function Assets() {
  const settings = useSettings((s) => s.settings)
  const env = useSettings((s) => s.env)
  const appTheme = resolveTheme(settings, env)
  const project = useDoc((s) => s.project?.id ?? null)
  const components = useSystem(project).components
  const [view, setView] = useState<'components' | 'kits' | 'grounds'>('components')
  const [themeMode, setThemeMode] = useState<'light' | 'dark'>(appTheme)
  const [query, setQuery] = useState('')
  const [kits, setKits] = useState<DesignKit[]>(inTauri ? [] : PREVIEW_KITS)
  const [patterns, setPatterns] = useState<DesignPatternMeta[]>(inTauri ? [] : PREVIEW_PATTERNS)
  const [grounds, setGrounds] = useState<BackgroundItem[]>(inTauri ? [] : PREVIEW_GROUNDS)
  const [busyId, setBusyId] = useState<string | null>(null)

  useEffect(() => {
    setThemeMode(appTheme)
  }, [appTheme])

  useEffect(() => {
    if (!inTauri) return
    void Promise.all([commands.designKitsList(), commands.designPatternsList(), commands.backgroundsList(null)])
      .then(([k, p, b]) => {
        setKits(k)
        setPatterns(p)
        setGrounds(b)
      })
      .catch(() => {})
  }, [])

  const q = query.trim().toLowerCase()
  const filteredPatterns = useMemo(() => {
    if (!q) return patterns
    return patterns.filter(
      (p) =>
        p.name.toLowerCase().includes(q) ||
        p.summary.toLowerCase().includes(q) ||
        p.kitId.toLowerCase().includes(q) ||
        p.tags.some((t) => t.toLowerCase().includes(q)),
    )
  }, [patterns, q])

  const filteredGrounds = useMemo(() => {
    if (!q) return grounds
    return grounds.filter(
      (g) => g.name.toLowerCase().includes(q) || g.mood.toLowerCase().includes(q) || g.theme.toLowerCase().includes(q),
    )
  }, [grounds, q])

  const insertPattern = async (pat: DesignPatternMeta) => {
    setBusyId(pat.id)
    try {
      let html = ''
      let w = pat.defaultWidth ?? 640
      let h = pat.defaultHeight ?? 360
      if (inTauri) {
        const res = await commands.designPatternHtml(pat.id, themeMode)
        html = res.html
        w = res.defaultWidth ?? w
        h = res.defaultHeight ?? h
      } else {
        html = `<section data-b-name="${pat.name}" style="padding:24px;border-radius:16px;background:${themeMode === 'dark' ? '#14161b' : '#ffffff'};color:${themeMode === 'dark' ? '#f8fafc' : '#0f172a'};font-family:Geist,sans-serif"><h3 style="margin:0">${pat.name}</h3><p style="margin:8px 0 0;opacity:0.75">${pat.summary}</p></section>`
      }
      const doc = useDoc.getState()
      const targetFrame = activeFrameId()
      if (targetFrame) {
        const r = await doc.ops(targetFrame, [{ op: 'insert_html', parent: targetFrame, html, position: 'last' }])
        if (r?.created?.[0]) useSel.getState().set([r.created[0]])
        doc.say(`Inserted ${pat.name}`, 'info')
      } else {
        const { x, y } = nextFrameOrigin()
        const pad = 48
        const frameId = await doc.createFrame({ x, y, w: w + pad * 2, h: h + pad * 2 }, pat.name)
        if (frameId) {
          const ground = themeMode === 'dark' ? '#0b0d12' : '#f4f6f8'
          await doc.ops(frameId, [
            {
              op: 'set_styles',
              id: frameId,
              styles: {
                background: ground,
                padding: `${pad}px`,
                display: 'flex',
                // The pattern spans its designed width (the frame is that plus padding).
                'flex-direction': 'column',
                'justify-content': 'center',
              },
            },
            { op: 'insert_html', parent: frameId, html, position: 'last' },
          ])
          useSel.getState().set([frameId])
          doc.say(`Created ${pat.name} frame`, 'info')
        }
      }
    } finally {
      setBusyId(null)
    }
  }

  const applyGround = async (bg: BackgroundItem) => {
    setBusyId(bg.id)
    try {
      const doc = useDoc.getState()
      const targetFrame = activeFrameId()
      if (targetFrame) {
        await doc.ops(targetFrame, [
          { op: 'set_styles', id: targetFrame, styles: { background: bg.css, color: bg.textColor } },
        ])
        doc.say(`Applied ${bg.name} background`, 'info')
      } else {
        const { x, y } = nextFrameOrigin()
        const frameId = await doc.createFrame({ x, y, w: 1280, h: 760 }, bg.name)
        if (frameId) {
          await doc.ops(frameId, [
            { op: 'set_styles', id: frameId, styles: { background: bg.css, color: bg.textColor, padding: '64px' } },
          ])
          useSel.getState().set([frameId])
          doc.say(`Created ${bg.name} canvas`, 'info')
        }
      }
    } finally {
      setBusyId(null)
    }
  }

  const kitById = useMemo(() => new Map(kits.map((k) => [k.id, k])), [kits])

  // Kits grouped by their kit, in list order.
  const kitGroups = useMemo(() => {
    const m = new Map<string, DesignPatternMeta[]>()
    for (const p of filteredPatterns) m.set(p.kitId, [...(m.get(p.kitId) ?? []), p])
    return [...m]
  }, [filteredPatterns])

  return (
    <div className="flex h-full flex-col" data-assets>
      <div className="space-y-3 px-3 pt-1 pb-3">
        <LibrarySwitch value={view} onChange={setView} />
        <label className="assets-search flex h-8 items-center gap-2 rounded-control px-2.5 text-ink-3">
          <I.search size={14} className="shrink-0" />
          <input
            placeholder={
              view === 'components' ? 'Search components' : view === 'kits' ? 'Search kits' : 'Search grounds'
            }
            aria-label="Search assets"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="t-body w-full bg-transparent text-ink outline-none placeholder:text-ink-3"
          />
        </label>
      </div>

      <div className="min-h-0 flex-1 overflow-auto px-3 pb-4">
        {view === 'components' ? (
          <ComponentAssets components={components} query={query} />
        ) : view === 'kits' ? (
          <div data-kits>
            <div className="flex items-center justify-between gap-2 pb-1 pl-2">
              <span className="t-secondary text-ink-3">Insert in</span>
              <Segmented<'light' | 'dark'>
                label="Blueprint theme"
                value={themeMode}
                onChange={setThemeMode}
                options={[
                  { value: 'light', label: '', icon: I.sun, title: 'Light' },
                  { value: 'dark', label: '', icon: I.moon, title: 'Dark' },
                ]}
              />
            </div>
            {kitGroups.length === 0 ? (
              <p className="px-2 py-6 text-center text-[12px] text-ink-3">No kits match “{query}”.</p>
            ) : (
              kitGroups.map(([kitId, list]) => (
                <div key={kitId} className="mt-4">
                  <p className="t-label truncate px-2 pb-1.5 text-ink-3">{kitById.get(kitId)?.name ?? kitId}</p>
                  <ul>
                    {list.map((pat) => (
                      <li key={pat.id}>
                        <button
                          type="button"
                          disabled={busyId === pat.id}
                          onClick={() => void insertPattern(pat)}
                          title={pat.summary}
                          className="group flex h-8 w-full items-center gap-2 rounded-[7px] px-2 text-left transition-colors motion hover:bg-[var(--hover)] active:bg-[var(--press)] disabled:opacity-50"
                        >
                          <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{pat.name}</span>
                          <span className="t-num shrink-0 font-mono text-[10.5px] text-ink-3 group-hover:hidden">
                            {Math.round(pat.defaultWidth ?? 0)}×{Math.round(pat.defaultHeight ?? 0)}
                          </span>
                          <I.plus size={13} className="hidden shrink-0 text-accent group-hover:block" />
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
              ))
            )}
          </div>
        ) : filteredGrounds.length === 0 ? (
          <p className="px-2 py-6 text-center text-[12px] text-ink-3">No grounds match “{query}”.</p>
        ) : (
          <div className="grid grid-cols-2 gap-2">
            {filteredGrounds.map((bg) => (
              <button
                key={bg.id}
                type="button"
                disabled={busyId === bg.id}
                onClick={() => void applyGround(bg)}
                className="group flex flex-col gap-1.5 rounded-[10px] p-1 text-left transition-colors motion hover:bg-[var(--hover)] disabled:opacity-50"
              >
                <span
                  className="block h-16 w-full rounded-[7px] shadow-[inset_0_0_0_1px_var(--hairline)] transition-transform motion group-active:scale-[0.98]"
                  style={{ background: bg.css }}
                  aria-hidden
                />
                <span className="block px-1 pb-0.5">
                  <span className="block truncate text-[11.5px] font-medium text-ink">{bg.name}</span>
                  <span className="block text-[10.5px] text-ink-3 capitalize">{bg.mood}</span>
                </span>
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  )
}

/** A component's main, drawn small. */
function Thumb({ c }: { c: Component }) {
  const [doc, setDoc] = useState<string | null>(null)
  const rev = useDoc((s) => (s.pageId === c.page ? s.nodes.get(c.main) : null))
  // biome-ignore lint/correctness/useExhaustiveDependencies: redraw when the main changes
  useEffect(() => {
    let alive = true
    void layerDocument(c.page, c.main)
      .then((d) => alive && setDoc(d))
      .catch(() => alive && setDoc(null))
    return () => {
      alive = false
    }
  }, [c.page, c.main, c.updated, rev])
  return doc ? (
    <iframe
      title={`${c.name} preview`}
      sandbox=""
      srcDoc={doc}
      className="pointer-events-none block h-[72px] w-full border-0"
      tabIndex={-1}
    />
  ) : (
    <div className="flex h-[72px] items-center justify-center text-ink-3">
      <I.component size={18} />
    </div>
  )
}

function ComponentAssets({ components, query }: { components: Component[]; query: string }) {
  const project = useDoc((s) => s.project?.id ?? null)
  const pageId = useDoc((s) => s.pageId)
  const [repoComps, setRepoComps] = useState<RepoComponent[]>([])
  const [importing, setImporting] = useState<string | null>(null)

  useEffect(() => {
    if (!inTauri || !project) {
      setRepoComps([])
      return
    }
    let alive = true
    commands
      .repoScan(project, false)
      .then((s) => alive && setRepoComps(s.components.slice(0, 40)))
      .catch(() => alive && setRepoComps([]))
    return () => {
      alive = false
    }
  }, [project])

  const q = query.trim().toLowerCase()
  const shown = components.filter(
    (c) => !q || c.name.toLowerCase().includes(q) || c.description?.toLowerCase().includes(q),
  )
  const repoShown = repoComps.filter(
    (rc) =>
      (!q || rc.name.toLowerCase().includes(q) || rc.path.toLowerCase().includes(q)) &&
      !components.some((c) => c.code?.path === rc.path && c.code?.export === rc.export),
  )

  const importRepoComp = async (rc: RepoComponent) => {
    if (!project || !pageId) return
    setImporting(`${rc.path}:${rc.name}`)
    try {
      const made = await changeDesign(project, () => componentsApi.importFromRepo(project, pageId, rc.name))
      if (made) {
        useSel.getState().set([made.main])
        zoomToIds([made.main])
        useDoc.getState().say(`Imported ${rc.name} from ${rc.path}`, 'info')
      }
    } catch (e) {
      useDoc.getState().say(String(e instanceof Error ? e.message : e), 'error')
    } finally {
      setImporting(null)
    }
  }

  if (!components.length && !repoShown.length)
    return (
      <p className="px-2 py-6 text-center text-[12px] leading-[18px] text-ink-3">
        No components yet. Select a layer and press <span className="font-medium text-ink-2">Ctrl+Alt+K</span>, or link
        a code repo to import real components.
      </p>
    )
  if (!shown.length && !repoShown.length)
    return <p className="px-2 py-6 text-center text-[12px] text-ink-3">No components match “{query}”.</p>
  const groups = new Map<string, Component[]>()
  for (const c of shown) {
    const g = c.library ? `lib:${c.library.library}` : 'local'
    groups.set(g, [...(groups.get(g) ?? []), c])
  }
  return (
    <div className="flex flex-col gap-3" data-component-assets>
      {[...groups].map(([g, list]) => (
        <div key={g}>
          <div className="t-label mb-1.5 px-1 text-ink-3">{g === 'local' ? 'This project' : 'Library'}</div>
          <div className="grid grid-cols-2 gap-1.5">
            {list.map((c) => (
              <button
                key={c.id}
                type="button"
                draggable
                data-component={c.name}
                aria-label={`Place ${c.name}`}
                onDragStart={(e) => {
                  e.dataTransfer.setData('application/x-beryl-component', c.id)
                  e.dataTransfer.effectAllowed = 'copy'
                }}
                onClick={() => void placeComponent(c.id)}
                className="group flex flex-col overflow-hidden rounded-[9px] bg-surface-2 text-left shadow-[inset_0_0_0_1px_var(--hairline)] transition-colors motion hover:shadow-[inset_0_0_0_1px_#7c3aed]"
              >
                <span className="relative block border-b border-hairline bg-[var(--canvas,transparent)]">
                  <Thumb c={c} />
                  {c.code && (
                    <span
                      title={`Synced with ${c.code.path}`}
                      className="absolute top-1 right-1 rounded bg-[#7c3aed]/90 px-1 py-0.5 font-mono text-[9px] leading-none font-medium text-white"
                    >
                      &lt;/&gt;
                    </span>
                  )}
                </span>
                <span className="flex items-center gap-1 px-2 pt-1.5 pb-0.5">
                  <I.component size={11} className="shrink-0 text-[#7c3aed] dark:text-[#a78bfa]" />
                  <span className="min-w-0 flex-1 truncate text-[11.5px] font-medium text-ink">{c.name}</span>
                </span>
                <span className="px-2 pb-1.5 text-[10px] text-ink-3">
                  {c.props.length > 0 ? `${c.props.length} prop${c.props.length === 1 ? '' : 's'}` : 'Component'}
                  {c.variants.length > 0 ? ` · ${c.variants.length} var` : ''}
                </span>
              </button>
            ))}
          </div>
        </div>
      ))}
      {repoShown.length > 0 && (
        <div>
          <div className="t-label mb-1.5 flex items-center justify-between px-1 text-ink-3">
            <span>From linked repo</span>
            <span className="font-mono text-[10px]">{repoShown.length}</span>
          </div>
          <ul className="space-y-0.5">
            {repoShown.slice(0, 16).map((rc) => {
              const key = `${rc.path}:${rc.name}`
              const busy = importing === key
              return (
                <li key={key}>
                  <button
                    type="button"
                    disabled={busy}
                    title={`Import ${rc.name} (${rc.path}) onto the canvas`}
                    onClick={() => void importRepoComp(rc)}
                    className="group flex h-8 w-full items-center gap-2 rounded-[7px] px-2 text-left transition-colors motion hover:bg-[var(--hover)] disabled:opacity-50"
                  >
                    <I.code size={12} className="shrink-0 text-[#7c3aed] dark:text-[#a78bfa]" />
                    <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{rc.name}</span>
                    <span className="shrink-0 font-mono text-[10px] text-ink-3 group-hover:hidden">
                      {rc.props.length > 0 ? `${rc.props.length}p` : rc.framework}
                    </span>
                    <I.plus
                      size={13}
                      className="hidden shrink-0 text-[#7c3aed] group-hover:block dark:text-[#a78bfa]"
                    />
                  </button>
                </li>
              )
            })}
          </ul>
        </div>
      )}
    </div>
  )
}

type Library = 'components' | 'kits' | 'grounds'
const LIBRARIES: [Library, string][] = [
  ['components', 'Components'],
  ['kits', 'Kits'],
  ['grounds', 'Grounds'],
]

/** Components, Kits and Grounds on one line, with a thumb that slides to the chosen one. */
function LibrarySwitch({ value, onChange }: { value: Library; onChange: (v: Library) => void }) {
  const wrap = useRef<HTMLDivElement>(null)
  const [thumb, setThumb] = useState<{ x: number; w: number } | null>(null)
  useLayoutEffect(() => {
    const el = wrap.current
    if (!el) return
    const place = () => {
      const on = el.querySelector<HTMLElement>(`[data-library="${value}"]`)
      if (on) setThumb({ x: on.offsetLeft, w: on.offsetWidth })
    }
    place()
    const ro = new ResizeObserver(place)
    ro.observe(el)
    return () => ro.disconnect()
  }, [value])
  return (
    <div
      ref={wrap}
      role="radiogroup"
      aria-label="Asset library"
      className="seg relative flex h-8 w-full items-stretch gap-0.5 p-[var(--seg-inset)]"
      onKeyDown={radioKeys}
    >
      {thumb && (
        <span
          aria-hidden
          className="seg-thumb absolute top-[var(--seg-inset)] bottom-[var(--seg-inset)] left-0"
          style={{ width: thumb.w, transform: `translateX(${thumb.x}px)` }}
        />
      )}
      {LIBRARIES.map(([v, label]) => (
        // biome-ignore lint/a11y/useSemanticElements: a styled radio
        <button
          key={v}
          type="button"
          role="radio"
          data-library={v}
          aria-checked={value === v}
          tabIndex={value === v ? 0 : -1}
          onClick={() => onChange(v)}
          className={cx(
            'relative z-[1] flex min-w-0 flex-auto items-center justify-center rounded-[6px] px-2 text-[12px] font-medium whitespace-nowrap transition-colors motion',
            value === v ? 'text-ink' : 'text-ink-2 hover:text-ink',
          )}
        >
          <span className="cap">{label}</span>
        </button>
      ))}
    </div>
  )
}
