// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The editor shell (BUILD §12 Layout): title bar on the window base; below it the canvas area,
 * inset by thin window-edge rails, with islands floating over it at 8 px gaps.
 */

import * as RTooltip from '@radix-ui/react-tooltip'
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { AskDialog, useMcpBridge } from '../agents/bridge'
import { ensureTaskRunner } from '../agents/taskRunner'
import { grabSelection } from '../canvas/grab'
import { LayerMenu } from '../canvas/LayerMenu'
import { ensureCollab } from '../collab/store'
import { ensureDesign } from '../design/system'
import { useDoc } from '../doc/store'
import { CompareDraft } from '../drafts/CompareDraft'
import { CompareRepo } from '../drafts/CompareRepo'
import { DraftBar } from '../drafts/DraftBar'
import { Timeline } from '../motion/Timeline'
import { ChangeReview } from '../review/ChangeReview'
import { useSettings } from '../state/settings'
import { TOOLS, useUi } from '../state/ui'
import { useWorkspace } from '../state/workspace'
import { cx } from '../ui/kit'
import { effectiveMaterial } from '../ui/theme'
import { ActionRow } from './ActionRow'
import { DockedDock, FloatingDock, toggled, useDock } from './AgentDock'
import { BackupsDialog } from './Backups'
import { Canvas } from './Canvas'
import { CanvasExtras } from './CanvasExtras'
import { CommandPalette } from './CommandPalette'
import { DataDialog } from './DataDialog'
import { DiagramDialog } from './DiagramDialog'
import { ExportDialog } from './ExportDialog'
import { FindBar } from './FindBar'
import { Home } from './Home'
import { ImportReportDialog } from './ImportReportDialog'
import { Inspector } from './Inspector'
import { LeftIsland } from './LeftIsland'
import { Notice } from './Notice'
import { Onboarding } from './Onboarding'
import { Player } from './Player'
import { SettingsDialog } from './SettingsDialog'
import { TitleBar } from './TitleBar'
import { ToolRail } from './ToolRail'
import { useThumbnails } from './thumbnails'
import { UpdatePopup } from './UpdatePopup'
import { useAutoVersions } from './Versions'
import { WebImportDialog } from './WebImportDialog'

const GAP = 8
const RAIL = 48

function isTyping(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null
  return !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)
}

function useShortcuts() {
  const update = useSettings((s) => s.update)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const ui = useUi.getState()
      const ws = useWorkspace.getState()
      if (e.ctrlKey && !e.altKey) {
        if (e.key === '\\') {
          e.preventDefault()
          update((s) => {
            const open = !(s.panels.leftOpen || s.panels.rightOpen)
            return { ...s, panels: { ...s.panels, leftOpen: open, rightOpen: open } }
          })
        } else if (e.key.toLowerCase() === 'j') {
          e.preventDefault()
          update((s) => {
            const d = s.panels.dock
            const next = toggled(d)
            return { ...s, panels: { ...s.panels, dock: { ...d, ...next } } }
          })
        } else if (e.key === ',') {
          e.preventDefault()
          ui.openSettings()
        } else if (e.key.toLowerCase() === 't' && !e.shiftKey) {
          e.preventDefault()
          void ws.newTab()
        } else if (e.key.toLowerCase() === 'w' && !e.shiftKey) {
          e.preventDefault()
          ws.beginClose(ws.activeId)
        } else if (/^[1-9]$/.test(e.key)) {
          e.preventDefault()
          ws.selectIndex(Number(e.key) - 1)
        } else if (e.key === 'Tab') {
          e.preventDefault()
          ws.cycle(e.shiftKey ? -1 : 1)
        } else if (['0', '=', '+', '-'].includes(e.key)) {
          // The canvas zooms (Canvas.tsx); here only the browser's own zoom is held back.
          e.preventDefault()
        } else if (e.key.toLowerCase() === 'g' && e.shiftKey) {
          e.preventDefault()
          const grabbed = grabSelection()
          if (grabbed.length > 0) {
            update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, open: true, mode: 'docked' } } }))
          }
        }
        return
      }
      if (e.shiftKey && e.code === 'Space' && !e.altKey && !e.metaKey && !isTyping(e) && !ui.settingsOpen) {
        e.preventDefault()
        window.dispatchEvent(new Event('beryl:mirror'))
        return
      }
      if (e.altKey || e.metaKey || e.shiftKey || isTyping(e) || ui.settingsOpen || ui.paletteOpen) return
      const tool = TOOLS.find((t) => t.key === e.key.toUpperCase())
      if (tool) ui.setTool(tool.id)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [update])
}

export function Shell() {
  useShortcuts()
  useAutoVersions()
  useThumbnails()
  useMcpBridge()
  useEffect(() => {
    void useWorkspace.getState().init()
    // Agents on the canvas and the task board run whether or not the dock is open (BUILD §9).
    ensureTaskRunner()
    ensureCollab()
    void ensureDesign()
  }, [])
  const home = useWorkspace((s) => s.ready && s.activeId === null)
  // The editor is built the first time a tab shows, then kept (see below).
  const [seen, setSeen] = useState(!home)
  if (!home && !seen) setSeen(true)
  const activeId = useWorkspace((s) => s.activeId)
  const pageId = useDoc((s) => s.pageId)
  const main = useRef<HTMLElement>(null)
  // Switching tabs or pages fades the canvas in instead of cutting; the panels and toolbars stay
  // perfectly still (moving the whole workspace read as the app trembling, D-150). Between home and
  // a tab the view rises in; the rise starts once the first frame is painted, so it is seen
  // rather than spent while the page builds.
  const wasHome = useRef(home)
  // biome-ignore lint/correctness/useExhaustiveDependencies: plays when the visible tab or page changes
  useLayoutEffect(() => {
    const el = main.current
    const crossing = wasHome.current !== home
    wasHome.current = home
    if (!el || matchMedia('(prefers-reduced-motion: reduce)').matches) return
    if (!crossing) {
      // Only the canvas content changes: fade it, move nothing.
      el.querySelector<HTMLElement>('.canvas-world')?.animate([{ opacity: 0.55 }, { opacity: 1 }], {
        duration: 180,
        easing: 'cubic-bezier(.22,1,.36,1)',
      })
      return
    }
    // Glass has no ground under the workspace: a fade let the window's backdrop show through the
    // whole view while the page built, a white flash over a light desktop (D-204). It only moves.
    const fade = document.documentElement.dataset.material !== 'glass'
    const play = () =>
      el.animate(
        [
          { opacity: fade ? 0.6 : 1, transform: 'translateY(6px) scale(0.995)' },
          { opacity: 1, transform: 'none' },
        ],
        { duration: 260, easing: 'cubic-bezier(.22,1,.36,1)' },
      )
    // Hold the start pose from the first paint, then move.
    if (fade) el.style.opacity = '0.6'
    el.style.transform = 'translateY(6px) scale(0.995)'
    const release = () => {
      el.style.opacity = ''
      el.style.transform = ''
    }
    let raf = requestAnimationFrame(() => {
      raf = requestAnimationFrame(() => {
        play()
        release()
      })
    })
    return () => {
      cancelAnimationFrame(raf)
      release()
    }
  }, [activeId, home, home ? null : pageId])
  const panels = useSettings((s) => s.settings.panels)
  const glass = useSettings((s) => effectiveMaterial(s.settings, s.env) === 'glass')
  const { dock } = useDock()
  const right$ = usePresence(dock.open && dock.mode === 'docked' && dock.side === 'right')
  const bottom$ = usePresence(dock.open && dock.mode === 'docked' && dock.side === 'bottom')
  const float$ = usePresence(dock.mode === 'bubble' || (dock.open && dock.mode === 'floating'))
  // The canvas edge follows the dock as it opens and closes, and only then, so resizing stays live.
  const dockMoving = right$.moving || bottom$.moving
  const dockedRight = right$.shown

  // The tools are a pill at the bottom (D-194) unless the setting puts them in the left rail.
  const toolsLeft = panels.tools === 'left'
  const row = useRef<HTMLDivElement>(null)
  const cluster = useRef<HTMLDivElement>(null)
  const pill = useRef<HTMLDivElement>(null)
  const place = useToolPill(row, cluster, pill, !toolsLeft && !home)
  // Full screen (D-198): the canvas runs edge to edge under the title bar and the panels float
  // over it. Framed glass keeps the canvas as its own sheet between the panels.
  const full = panels.canvas === 'full'
  const sheet = glass && !full
  const left = GAP + (panels.leftOpen ? panels.leftWidth + GAP : 0) + (toolsLeft ? RAIL + GAP : 0)
  const right = GAP + (panels.rightOpen ? panels.rightWidth + GAP : 0) + (dockedRight ? dock.width + GAP : 0)
  // Tools standing on the canvas's left edge (a narrow canvas) cover it: fitting stays clear of them.
  const clear = left + (!toolsLeft && !place.fits ? RAIL + GAP : 0)
  // Made again only when the canvas's edges move, so other shell re-renders skip it.
  const canvas = useMemo(
    () => <Canvas inset={sheet ? { left, right, y: GAP } : undefined} free={{ left: clear, right }} />,
    [sheet, left, clear, right],
  )
  const actionRow = useMemo(
    () => (
      <ActionRow left={sheet ? left + GAP : left} right={sheet ? right + GAP : right} top={sheet ? GAP * 2 : GAP} />
    ),
    [sheet, left, right],
  )

  return (
    <RTooltip.Provider delayDuration={500} skipDelayDuration={200}>
      <div className="flex h-full flex-col bg-window">
        {FIXED.Player}
        {FIXED.DiagramDialog}
        {FIXED.DataDialog}
        {FIXED.ExportDialog}
        {FIXED.BackupsDialog}
        {FIXED.ImportReportDialog}
        {FIXED.WebImportDialog}
        {FIXED.Notice}
        {FIXED.UpdatePopup}
        {FIXED.LayerMenu}
        {FIXED.ChangeReview}
        {FIXED.CompareDraft}
        {FIXED.CompareRepo}
        {FIXED.TitleBar}
        <main
          ref={main}
          data-dock-moving={dockMoving || undefined}
          data-canvas-mode={full && !home ? 'full' : undefined}
          className={cx(
            'workspace relative min-h-0 flex-1 overflow-clip',
            full && !home ? 'mt-0' : 'mx-1.5 mt-1.5 mb-1.5 rounded-[12px] shadow-[0_0_0_1px_var(--hairline)]',
          )}
        >
          {home && FIXED.Home}
          {/* The editor stays mounted under the home screen, hidden and inert (D-204): coming back
              to a tab then updates it instead of building every panel, toolbar and the dock again,
              which held the switch for most of its time. Going home still lets go of the page. */}
          {seen && (
            <div style={{ display: home ? 'none' : 'contents' }} inert={home || undefined}>
              {canvas}

              {/* Glass: the row sits inside the canvas sheet, a gap in from its edges. */}
              {actionRow}

              {/* Above the canvas's own tool layers (the pen's is z-20), so with a drawing tool on the
                  panels, the tools and the zoom cluster still take clicks. */}
              <div className="pointer-events-none absolute inset-0 z-20 flex gap-2 p-2">
                {panels.leftOpen && <div className="pointer-events-auto flex">{FIXED.LeftIsland}</div>}
                {toolsLeft && <div className="pointer-events-auto flex">{FIXED.ToolRail}</div>}

                <div className="relative flex min-w-0 flex-1 flex-col gap-2 pt-[52px]">
                  {/* Too narrow for the pill beside the zoom cluster: the rail stands on the canvas's left edge instead. */}
                  {!toolsLeft && !place.fits && (
                    <div className={cx('pointer-events-auto absolute top-[52px] flex', sheet ? 'left-2' : 'left-0')}>
                      {FIXED.ToolRail}
                    </div>
                  )}
                  {FIXED.DraftBar}
                  {FIXED.FindBar}
                  <div className="min-h-0 flex-1" />
                  {/* Sits as far in from the canvas edge as the action row does at the top. The tool pill
                      shares this row with the zoom cluster and never reaches it (D-194). */}
                  <div ref={row} className={cx('relative flex justify-end', sheet ? 'pb-2' : 'pb-1')}>
                    {!toolsLeft && place.fits && (
                      <div
                        ref={pill}
                        className="pointer-events-auto absolute"
                        style={{ left: place.left, bottom: sheet ? 8 : 4 }}
                      >
                        {FIXED.ToolRailRow}
                      </div>
                    )}
                    <div ref={cluster} className="pointer-events-auto">
                      {FIXED.CanvasExtras}
                    </div>
                  </div>
                  {FIXED.Timeline}
                  {bottom$.mounted && (
                    <div
                      className="dock-presence pointer-events-auto overflow-hidden"
                      data-side="bottom"
                      data-moving={bottom$.moving || undefined}
                      data-shown={bottom$.shown || undefined}
                      style={{ height: bottom$.shown ? dock.height : 0, marginTop: bottom$.shown ? 0 : -8 }}
                    >
                      {FIXED.DockedDock}
                    </div>
                  )}
                </div>

                {right$.mounted && (
                  <div
                    className="dock-presence pointer-events-auto flex justify-end overflow-hidden"
                    data-moving={right$.moving || undefined}
                    data-shown={right$.shown || undefined}
                    style={{ width: right$.shown ? dock.width : 0, marginLeft: right$.shown ? 0 : -8 }}
                  >
                    {FIXED.DockedDock}
                  </div>
                )}
                {panels.rightOpen && <div className="pointer-events-auto flex">{FIXED.Inspector}</div>}
              </div>

              {float$.mounted && (
                <div className="dock-float-presence" data-shown={float$.shown || undefined}>
                  {FIXED.FloatingDock}
                </div>
              )}
            </div>
          )}
        </main>
        {FIXED.SettingsDialog}
        {FIXED.Onboarding}
        {FIXED.AskDialog}
        {FIXED.CommandPalette}
      </div>
    </RTooltip.Provider>
  )
}

/**
 * The shell's parts that take no props, made once: when the shell re-renders (the dock opening,
 * a panel resizing) React skips them, and they update only from their own stores. Without this,
 * each dock animation step re-rendered every panel and dialog (D-203).
 */
const FIXED = {
  Player: <Player />,
  DiagramDialog: <DiagramDialog />,
  DataDialog: <DataDialog />,
  ExportDialog: <ExportDialog />,
  // Opened from Settings › Projects or the palette, from any tab (D-204).
  BackupsDialog: <BackupsDialog />,
  ImportReportDialog: <ImportReportDialog />,
  WebImportDialog: <WebImportDialog />,
  Notice: <Notice />,
  UpdatePopup: <UpdatePopup />,
  // Outside the canvas: inside it, the canvas captures the pointer and no item gets its click.
  LayerMenu: <LayerMenu />,
  ChangeReview: <ChangeReview />,
  CompareDraft: <CompareDraft />,
  CompareRepo: <CompareRepo />,
  DraftBar: <DraftBar />,
  FindBar: <FindBar />,
  Timeline: <Timeline />,
  TitleBar: <TitleBar />,
  Home: <Home />,
  LeftIsland: <LeftIsland />,
  DockedDock: <DockedDock />,
  Inspector: <Inspector />,
  FloatingDock: <FloatingDock />,
  SettingsDialog: <SettingsDialog />,
  Onboarding: <Onboarding />,
  AskDialog: <AskDialog />,
  CommandPalette: <CommandPalette />,
  CanvasExtras: <CanvasExtras />,
  ToolRail: <ToolRail />,
  ToolRailRow: <ToolRail orientation="horizontal" />,
}

/** The pill's width before it has been measured: nine 32 px tools, two dividers and padding. */
const PILL_W = 350
/** The least space kept between the pill and the zoom cluster, and from the canvas edge. */
const PILL_GAP = 12

/**
 * Where the tool pill sits in the bottom row: centred on the canvas, moved left only as far as
 * keeps it 12 px clear of the zoom cluster, and `fits: false` when even that leaves no room (the
 * rail then stands on the canvas edge instead). The cluster's width counts the minimap above it.
 */
function useToolPill(
  row: React.RefObject<HTMLDivElement | null>,
  cluster: React.RefObject<HTMLDivElement | null>,
  pill: React.RefObject<HTMLDivElement | null>,
  on: boolean,
) {
  // The pill's place is written straight to its style as the row resizes (every frame while the
  // dock slides); React hears only when it stops or starts fitting (D-203).
  const [fits, setFits] = useState(true)
  const left = useRef(PILL_GAP)
  useLayoutEffect(() => {
    if (!on) return
    let w = PILL_W
    const measure = () => {
      const r = row.current?.clientWidth ?? 0
      const c = cluster.current?.offsetWidth ?? 0
      w = pill.current?.offsetWidth || w
      const room = r - c - PILL_GAP - w
      left.current = Math.max(PILL_GAP, Math.min((r - w) / 2, room))
      if (pill.current) pill.current.style.left = `${left.current}px`
      setFits(r === 0 || room >= PILL_GAP)
    }
    measure()
    const ro = new ResizeObserver(measure)
    for (const el of [row.current, cluster.current, pill.current]) if (el) ro.observe(el)
    // The pill mounts after the first measure when it starts out fitting; watch it once it exists.
    const mo = new MutationObserver(() => {
      if (pill.current) ro.observe(pill.current)
      measure()
    })
    if (row.current) mo.observe(row.current, { childList: true })
    return () => {
      ro.disconnect()
      mo.disconnect()
    }
  }, [on, row, cluster, pill])
  return { fits, left: left.current }
}

/** How long the dock takes to open or close; matches `--dur-slide`. */
const DOCK_MS = 220

/**
 * Keeps something mounted while it animates out, and gives it one frame at its closed size before
 * it animates in. `shown` is the target size; `moving` is true only during the animation.
 */
function usePresence(want: boolean) {
  const [phase, setPhase] = useState<'closed' | 'pre' | 'enter' | 'open' | 'exit'>(want ? 'open' : 'closed')
  useLayoutEffect(() => {
    if (want && (phase === 'closed' || phase === 'exit')) setPhase('pre')
    else if (!want && (phase === 'open' || phase === 'enter' || phase === 'pre')) setPhase('exit')
  }, [want, phase])
  useEffect(() => {
    if (phase === 'pre') {
      // Paint once at the closed size, then grow: two frames so the start is committed.
      let r2 = 0
      const r1 = requestAnimationFrame(() => {
        r2 = requestAnimationFrame(() => setPhase('enter'))
      })
      return () => {
        cancelAnimationFrame(r1)
        cancelAnimationFrame(r2)
      }
    }
    if (phase === 'enter' || phase === 'exit') {
      const t = setTimeout(() => setPhase(phase === 'enter' ? 'open' : 'closed'), DOCK_MS + 20)
      return () => clearTimeout(t)
    }
  }, [phase])
  return {
    mounted: phase !== 'closed',
    shown: phase === 'enter' || phase === 'open',
    moving: phase === 'pre' || phase === 'enter' || phase === 'exit',
  }
}
