// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The main window's side of Beryl's MCP server (BUILD §7):
 * - it reports where the user is looking (project, page, selection, visible area), so agents
 *   default to the frontmost tab and `get_selection` answers;
 * - it hands Rust the frame base styles and the font library, so Rust can render frames;
 * - it shows the questions tools that reach outside Beryl ask before they run;
 * - it keeps the status line each agent sets.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { listen } from '@tauri-apps/api/event'
import { useEffect } from 'react'
import { create } from 'zustand'
import { commands } from '../bindings'
import { zoomToIds } from '../canvas/commands'
import { FONTS, loadLibraryFonts, loadProjectFonts } from '../canvas/fonts'
import { BASE_CSS } from '../canvas/runtime'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { inTauri, useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { firstVisit, useWorkspace } from '../state/workspace'
import { Button } from '../ui/kit'

interface Ask {
  id: number
  client: string
  title: string
  detail: string
}

interface AgentsState {
  asks: Ask[]
  /** Client → its status line. */
  status: Record<string, string>
}

export const useAgents = create<AgentsState>(() => ({ asks: [], status: {} }))

/** The client name as people know it ("claude-code" → "Claude Code"). */
export function clientLabel(client: string): string {
  if (client === 'beryl') return 'Agent'
  return client.replace(/[-_]+/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())
}

function sendFocus() {
  const { project, pageId } = useDoc.getState()
  const { zoom, panX, panY } = useUi.getState()
  void commands.mcpFocus({
    project: project?.id ?? null,
    page: pageId,
    selection: useSel.getState().ids,
    visible: { x: -panX / zoom, y: -panY / zoom, w: innerWidth / zoom, h: innerHeight / zoom },
  })
}

export function useMcpBridge() {
  useEffect(() => {
    if (!inTauri) return
    void commands.renderSetAssets(
      BASE_CSS,
      FONTS.flatMap((f) =>
        f.faces.map((face) => ({
          family: f.family,
          url: new URL(face.url, location.href).href,
          weight: face.weight,
          style: face.style,
        })),
      ),
    )
    let t: ReturnType<typeof setTimeout> | undefined
    const later = () => {
      clearTimeout(t)
      t = setTimeout(sendFocus, 150)
    }
    sendFocus()
    void loadProjectFonts(useDoc.getState().project?.id ?? null)
    void loadLibraryFonts()
    const unsubs = [
      useDoc.subscribe((d, p) => {
        if (d.project?.id !== p.project?.id) void loadProjectFonts(d.project?.id ?? null)
        if (d.project !== p.project || d.pageId !== p.pageId) later()
      }),
      useSel.subscribe((s, p) => (s.ids !== p.ids ? later() : undefined)),
      useUi.subscribe((s, p) => (s.zoom !== p.zoom || s.panX !== p.panX || s.panY !== p.panY ? later() : undefined)),
    ]
    const stops = [
      listen<Ask>('mcp-ask', (e) => useAgents.setState((s) => ({ asks: [...s.asks, e.payload] }))),
      // A question nobody answered in time: the agent has been told; take it off the screen.
      listen<number>('mcp-ask-expired', (e) =>
        useAgents.setState((s) => ({ asks: s.asks.filter((a) => a.id !== e.payload) })),
      ),
      listen<AppCommand>('app-command', (e) => void runAppCommand(e.payload)),
      listen<{ client: string; line: string }>('agent-status', (e) =>
        useAgents.setState((s) => ({ status: { ...s.status, [e.payload.client]: e.payload.line } })),
      ),
      listen('library-changed', () => void loadLibraryFonts()),
      listen<{ project?: string }>(
        'project-fonts-changed',
        () => void loadProjectFonts(useDoc.getState().project?.id ?? null),
      ),
    ]
    return () => {
      clearTimeout(t)
      for (const u of unsubs) u()
      for (const s of stops) void s.then((f) => f())
    }
  }, [])
}

/** What an agent asks the main window to do in the user's view (`app-command`, from the MCP tools). */
type AppCommand =
  | { kind: 'pages'; project: string; removed?: string }
  | { kind: 'show_page'; project: string; page: string; path: string | null }
  | { kind: 'select' | 'zoom'; project: string; page: string; ids: string[] }
  | { kind: 'projects' }
  | { kind: 'renamed'; project: string; name: string }

/** Resolves once `ok()` holds, checking each frame, or after `ms` regardless. */
function until(ok: () => boolean, ms = 2000): Promise<boolean> {
  const start = performance.now()
  return new Promise((done) => {
    const tick = () => {
      if (ok()) done(true)
      else if (performance.now() - start > ms) done(false)
      else requestAnimationFrame(tick)
    }
    tick()
  })
}

const onPage = (project: string, page: string) => {
  const d = useDoc.getState()
  return d.project?.id === project && d.pageId === page
}

/** One at a time: an agent's `zoom_to` right after `show_page` waits for that page, but never for long. */
let last: Promise<void> = Promise.resolve()
export function runAppCommand(c: AppCommand): Promise<void> {
  const soon = new Promise<void>((done) => setTimeout(done, 6000))
  last = last.then(() => Promise.race([run(c), soon])).catch(() => {})
  return last
}

async function run(c: AppCommand) {
  const doc = useDoc.getState()
  // An agent filed or created a project: the home screen's folders and cards follow (D-195).
  if (c.kind === 'projects') {
    await useWorkspace.getState().refreshRecent()
    return
  }
  // An agent renamed a project: its tabs and title follow.
  if (c.kind === 'renamed') {
    useWorkspace.setState((s) => ({
      tabs: s.tabs.map((t) => (t.project.id === c.project ? { ...t, project: { ...t.project, name: c.name } } : t)),
    }))
    if (doc.project?.id === c.project) useDoc.setState({ project: { ...doc.project, name: c.name } })
    await useWorkspace.getState().refreshRecent()
    return
  }
  if (c.kind === 'pages') {
    if (doc.project?.id === c.project) await doc.refreshPages()
    return
  }
  if (c.kind === 'show_page') {
    if (doc.project?.id !== c.project) {
      if (!c.path) return
      await useWorkspace.getState().openProject(c.path)
      if (!(await until(() => useDoc.getState().project?.id === c.project, 5000))) return
    }
    if (!useDoc.getState().pages.some((p) => p.id === c.page)) await useDoc.getState().refreshPages()
    await useDoc.getState().switchPage(c.page)
    return
  }
  // Selecting or zooming acts on the page the user is on; the layers may still be arriving.
  if (!onPage(c.project, c.page)) return
  await until(() => c.ids.every((id) => useDoc.getState().nodes.has(id)), 1500)
  const ids = c.ids.filter((id) => useDoc.getState().nodes.has(id))
  if (c.kind === 'select') useSel.getState().set(ids)
  else {
    // The page has its view now: opening it must not fit the whole page over this.
    firstVisit()
    requestAnimationFrame(() => zoomToIds(ids))
  }
}

function answer(id: number, allow: boolean) {
  useAgents.setState((s) => ({ asks: s.asks.filter((a) => a.id !== id) }))
  if (inTauri) commands.mcpAnswer(id, allow).catch(() => {})
}

/** Allows this and every waiting question, and gives agents full access from now on
 * (Settings › Agents › Permissions). */
function alwaysAllow() {
  useSettings.getState().update((s) => ({ ...s, libraryWithoutAsking: true }))
  for (const a of useAgents.getState().asks) answer(a.id, true)
}

/** One question at a time; closing it is "Don't allow". */
export function AskDialog() {
  const ask = useAgents((s) => s.asks[0])
  if (!ask) return null
  return (
    <Dialog.Root open onOpenChange={(open) => !open && answer(ask.id, false)}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.32)]" />
        <Dialog.Content className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 w-[min(440px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 rounded-dialog p-5 outline-none">
          <p className="t-label text-ink-3">{clientLabel(ask.client)} asks</p>
          <Dialog.Title className="t-body mt-1 text-[15px] font-semibold text-ink">{ask.title}</Dialog.Title>
          <Dialog.Description className="t-secondary mt-2 break-words whitespace-pre-wrap text-ink-2">
            {ask.detail}
          </Dialog.Description>
          <div className="mt-5 flex justify-end gap-2">
            <Button onClick={() => answer(ask.id, false)}>Don’t allow</Button>
            <Button onClick={alwaysAllow}>Always allow</Button>
            <Button variant="ink" onClick={() => answer(ask.id, true)}>
              Allow
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
