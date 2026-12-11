// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The editor shell (BUILD §12 Layout): title bar on the window base; below it the canvas area,
 * inset by thin window-edge rails, with islands floating over it at 8 px gaps.
 */

import * as RTooltip from '@radix-ui/react-tooltip'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { AskDialog, useMcpBridge } from '../agents/bridge'
import { ensureTaskRunner } from '../agents/taskRunner'
import { grabSelection } from '../canvas/grab'
import { ensureCollab } from '../collab/store'
import { ensureDesign } from '../design/system'
import { useDoc } from '../doc/store'
import { ChangeReview } from '../review/ChangeReview'
import { useSettings } from '../state/settings'
import { TOOLS, useUi } from '../state/ui'
import { useWorkspace } from '../state/workspace'
import { cx } from '../ui/kit'
import { effectiveMaterial } from '../ui/theme'
import { ActionRow } from './ActionRow'
import { DockedDock, FloatingDock, useDock } from './AgentDock'
import { Canvas } from './Canvas'
import { CanvasExtras } from './CanvasExtras'
import { CommandPalette } from './CommandPalette'
import { DiagramDialog } from './DiagramDialog'
import { ExportDialog } from './ExportDialog'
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
          // A minimized floating dock comes back rather than closing (D-194).
          update((s) => {
            const d = s.panels.dock
            const next = d.mode === 'floating' && d.minimized ? { open: true, minimized: false } : { open: !d.open }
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
        } else if (e.key === '0') {
          e.preventDefault()
          ui.setView({ zoom: 1 })
        } else if (e.key === '=' || e.key === '+') {
          e.preventDefault()
          ui.setView({ zoom: ui.zoom * 1.25 })
        } else if (e.key.toLowerCase() === 'g' && e.shiftKey) {
          e.preventDefault()
          const grabbed = grabSelection()
          if (grabbed.length > 0) {
            update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, open: true, mode: 'docked' } } }))
          }
        } else if (e.key === '-') {
          e.preventDefault()
          ui.setView({ zoom: ui.zoom / 1.25 })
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
  const activeId = useWorkspace((s) => s.activeId)
  const pageId = useDoc((s) => s.pageId)
  const main = useRef<HTMLElement>(null)
  // Switching tabs or pages fades the canvas in instead of cutting; the panels and toolbars stay
  // perfectly still (moving the whole workspace read as the app trembling, D-150). Between home and
  // a tab the whole view is mounted anew, which holds the main thread for a moment; that rise
  // starts once the first frame is painted, so it is seen rather than spent during the mount.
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
    const play = () =>
      el.animate(
        [
          { opacity: 0.6, transform: 'translateY(6px) scale(0.995)' },
          { opacity: 1, transform: 'none' },
        ],
        { duration: 260, easing: 'cubic-bezier(.22,1,.36,1)' },
      )
    // Hold the start pose from the first paint, then move.
    el.style.opacity = '0.6'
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

  return (
    <RTooltip.Provider delayDuration={500} skipDelayDuration={200}>
      <div className="flex h-full flex-col bg-window">
        <Player />
        <DiagramDialog />
        <ExportDialog />
        <ImportReportDialog />
        <WebImportDialog />
        <Notice />
        <ChangeReview />
        <TitleBar />
        <main
          ref={main}
          data-dock-moving={dockMoving || undefined}
          data-canvas-mode={full && !home ? 'full' : undefined}
          className={cx(
            'workspace relative min-h-0 flex-1 overflow-clip',
            full && !home ? 'mt-0' : 'mx-1.5 mt-1.5 mb-1.5 rounded-[12px] shadow-[0_0_0_1px_var(--hairline)]',
          )}
        >
          {home ? (
            <Home />
          ) : (
            <>
              <Canvas inset={sheet ? { left, right, y: GAP } : undefined} free={{ left, right }} />

              {/* Glass: the row sits inside the canvas sheet, a gap in from its edges. */}
              <ActionRow
                left={sheet ? left + GAP : left}
                right={sheet ? right + GAP : right}
                top={sheet ? GAP * 2 : GAP}
              />

              {/* Above the canvas's own tool layers (the pen's is z-20), so with a drawing tool on the
                  panels, the tools and the zoom cluster still take clicks. */}
              <div className="pointer-events-none absolute inset-0 z-20 flex gap-2 p-2">
                {panels.leftOpen && (
                  <div className="pointer-events-auto flex">
                    <LeftIsland />
                  </div>
                )}
                {toolsLeft && (
                  <div className="pointer-events-auto flex">
                    <ToolRail />
                  </div>
                )}

                <div className="relative flex min-w-0 flex-1 flex-col gap-2 pt-[52px]">
                  {/* Too narrow for the pill beside the zoom cluster: the rail stands on the canvas's left edge instead. */}
                  {!toolsLeft && !place.fits && (
                    <div className={cx('pointer-events-auto absolute top-[52px] flex', sheet ? 'left-2' : 'left-0')}>
                      <ToolRail />
                    </div>
                  )}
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
                        <ToolRail orientation="horizontal" />
                      </div>
                    )}
                    <div ref={cluster} className="pointer-events-auto">
                      <CanvasExtras />
                    </div>
                  </div>
                  {bottom$.mounted && (
                    <div
                      className="dock-presence pointer-events-auto overflow-hidden"
                      data-side="bottom"
                      data-moving={bottom$.moving || undefined}
                      data-shown={bottom$.shown || undefined}
                      style={{ height: bottom$.shown ? dock.height : 0, marginTop: bottom$.shown ? 0 : -8 }}
                    >
                      <DockedDock />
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
                    <DockedDock />
                  </div>
                )}
                {panels.rightOpen && (
                  <div className="pointer-events-auto flex">
                    <Inspector />
                  </div>
                )}
              </div>

              {float$.mounted && (
                <div className="dock-float-presence" data-shown={float$.shown || undefined}>
                  <FloatingDock />
                </div>
              )}
            </>
          )}
        </main>
        <SettingsDialog />
        <Onboarding />
        <AskDialog />
        <CommandPalette />
      </div>
    </RTooltip.Provider>
  )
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
  const [box, setBox] = useState({ r: 0, c: 0, w: PILL_W })
  useLayoutEffect(() => {
    if (!on) return
    const measure = () =>
      setBox((b) => {
        const next = {
          r: row.current?.clientWidth ?? 0,
          c: cluster.current?.offsetWidth ?? 0,
          w: pill.current?.offsetWidth || b.w,
        }
        return next.r === b.r && next.c === b.c && next.w === b.w ? b : next
      })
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
  const room = box.r - box.c - PILL_GAP - box.w
  const fits = box.r === 0 || room >= PILL_GAP
  return { fits, left: Math.max(PILL_GAP, Math.min((box.r - box.w) / 2, room)) }
}

/** How long the dock takes to open or close; matches `--dur-slide`. */
const DOCK_MS = 280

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
