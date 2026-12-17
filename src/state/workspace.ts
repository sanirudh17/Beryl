// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Projects and tabs (BUILD §9). A tab is one page of one project; tabs from several projects sit
 * side by side. With no tab active the home screen shows. The open tabs are remembered between
 * launches (only where they point, never document content: the engine owns that).
 */

import { create } from 'zustand'
import { backend, type FolderItem, type OpenProject, type RecentItem } from '../doc/backend'
import { useDoc } from '../doc/store'
import { inTauri } from './settings'
import { useUi, type View } from './ui'

export interface Tab {
  id: string
  project: OpenProject
  pageId: string | null
  /** The page's name, kept for tabs that are not showing. */
  title: string
  view: View
}

interface WorkspaceState {
  tabs: Tab[]
  /** null: the home screen. */
  activeId: string | null
  recent: RecentItem[]
  /** The home screen's folders (D-195). */
  folders: FolderItem[]
  ready: boolean
  /** The open tabs are restored and the active page loaded: the launch is complete. */
  restored: boolean

  init: () => Promise<void>
  refreshRecent: () => Promise<void>
  openProject: (path: string) => Promise<void>
  /** Opens a project that is already mounted in the engine (e.g. a joined room or saved copy). */
  openOpenedProject: (project: OpenProject) => Promise<void>
  /** `folder`: file it in this home-screen folder (New project inside a folder). */
  newProject: (folder?: string | null) => Promise<void>
  openFolder: () => Promise<void>
  /** Ctrl+T: a new page of the current project in a new tab (a new project from home). */
  newTab: () => Promise<void>
  closeTab: (id: string | null) => Promise<void>
  /** Closes a tab after its leave animation (the tab strip finishes it). */
  beginClose: (id: string | null) => void
  selectTab: (id: string) => Promise<void>
  selectIndex: (i: number) => void
  cycle: (dir: 1 | -1) => void
  moveTab: (from: number, to: number) => void
  goHome: () => Promise<void>
  pin: (path: string, pinned: boolean) => Promise<void>
  archive: (path: string, archived: boolean) => Promise<void>
  forget: (path: string) => Promise<void>
  /** Closes the project's tabs, then deletes its folder; a backup of it stays in Backups (D-202). */
  deleteProject: (path: string) => Promise<boolean>
  /** Restores a backup and opens it in a tab. */
  restoreBackup: (file: string) => Promise<boolean>
  /** A new folder, named after the others ("New folder 2"), holding `paths` if given. */
  createFolder: (paths?: string[]) => Promise<FolderItem | null>
  renameFolder: (id: string, name: string) => Promise<void>
  deleteFolder: (id: string) => Promise<void>
  /** Files projects in a folder, or takes them out with null. */
  fileProjects: (paths: string[], folder: string | null) => Promise<void>
}

/** "New folder", or "New folder 2" and on when taken. */
export function freshFolderName(taken: string[]): string {
  const names = new Set(taken.map((n) => n.toLowerCase()))
  if (!names.has('new folder')) return 'New folder'
  for (let i = 2; ; i++) if (!names.has(`new folder ${i}`)) return `New folder ${i}`
}

const SESSION_KEY = 'beryl.session'
const HOME_VIEW: View = { zoom: 1, panX: 0, panY: 0 }
let seq = 1
const tabId = () => `t${Date.now().toString(36)}${(seq++).toString(36)}`

interface Saved {
  tabs: { path: string; pageId: string | null; view: View }[]
  active: number
}

const say = (text: string) => useDoc.getState().say(text, 'error')

/** Tab-and-page pairs already shown; the canvas fits a page only on its first visit. */
const seen = new Set<string>()

/** True the first time the active tab shows its current page (and marks it shown). */
export function firstVisit(): boolean {
  const { tabs, activeId } = useWorkspace.getState()
  const t = tabs.find((x) => x.id === activeId)
  const pageId = useDoc.getState().pageId
  if (!t || !pageId) return false
  const k = `${t.id}:${pageId}`
  if (seen.has(k)) return false
  seen.add(k)
  return true
}

/** Hooks a host can set: called with the tab being left, before the page changes. */
export const leaving = new Set<(tab: Tab) => Promise<void> | void>()

/** The home screen is showing. The editor stays mounted under it (D-204), so its window-wide
 * shortcuts and clipboard handlers check this and stand aside. */
export const onHome = () => useWorkspace.getState().activeId === null

export const useWorkspace = create<WorkspaceState>((set, get) => {
  const persist = () => {
    const { tabs, activeId } = get()
    const saved: Saved = {
      tabs: tabs.map((t) => ({ path: t.project.path, pageId: t.pageId, view: t.view })),
      active: tabs.findIndex((t) => t.id === activeId),
    }
    try {
      localStorage.setItem(SESSION_KEY, JSON.stringify(saved))
    } catch {}
  }
  /** Writes the live camera into the active tab. */
  const stash = () => {
    const { tabs, activeId } = get()
    const { zoom, panX, panY } = useUi.getState()
    return tabs.map((t) => (t.id === activeId ? { ...t, view: { zoom, panX, panY } } : t))
  }
  const runLeaving = async () => {
    const t = get().tabs.find((x) => x.id === get().activeId)
    if (!t) return
    for (const fn of leaving) {
      try {
        await fn(t)
      } catch {}
    }
  }
  const activate = async (tabs: Tab[], id: string | null) => {
    await runLeaving()
    const t = tabs.find((x) => x.id === id) ?? null
    if (!t) {
      set({ tabs, activeId: null })
      persist()
      await useDoc.getState().hide()
      void get().refreshRecent()
      return
    }
    // Load first, then switch: the old view stays until the new page is ready, so the canvas
    // never paints an empty page between the two.
    try {
      await useDoc.getState().show(t.project, t.pageId)
    } finally {
      useUi.getState().setView(t.view)
      set({ tabs, activeId: t.id })
      persist()
    }
  }
  const tabFor = async (project: OpenProject, pageId: string | null = null, view = HOME_VIEW): Promise<Tab> => {
    const pages = await backend.pages(project.id)
    const page = pages.find((p) => p.id === pageId) ?? pages[0]
    return { id: tabId(), project, pageId: page?.id ?? null, title: page?.name ?? 'Untitled', view }
  }
  /** Closes projects no tab uses any more, so the engine lets go of them. */
  const release = async (tabs: Tab[], candidates: OpenProject[]) => {
    for (const p of candidates) if (!tabs.some((t) => t.project.id === p.id)) await backend.closeProject(p.id)
  }

  return {
    tabs: [],
    activeId: null,
    recent: [],
    folders: [],
    ready: false,
    restored: false,

    async init() {
      await backend.reset()
      await get().refreshRecent()
      let saved: Saved | null = null
      const forceHome = new URLSearchParams(location.search).has('home')
      try {
        if (!forceHome) saved = JSON.parse(localStorage.getItem(SESSION_KEY) ?? 'null')
      } catch {}
      const tabs: Tab[] = []
      for (const s of saved?.tabs ?? []) {
        try {
          const t = await tabFor(await backend.openProject(s.path), s.pageId, s.view)
          // A restored tab brings back its own camera rather than fitting.
          if (t.pageId) seen.add(`${t.id}:${t.pageId}`)
          tabs.push(t)
        } catch {
          // Moved or deleted since: the home screen marks it.
        }
      }
      // The browser preview opens its sample project, so the canvas shows straight away.
      if (!tabs.length && !inTauri && !forceHome) {
        const first = get().recent[0]
        if (first) tabs.push(await tabFor(await backend.openProject(first.path)))
      }
      const active = tabs[Math.max(0, Math.min(tabs.length - 1, saved?.active ?? 0))] ?? null
      set({ ready: true })
      try {
        await activate(tabs, active?.id ?? null)
      } finally {
        set({ restored: true })
      }
    },

    async refreshRecent() {
      try {
        const [recent, folders] = await Promise.all([backend.recent(), backend.folders()])
        set({ recent, folders })
      } catch (e) {
        say(`Could not read recent projects: ${(e as Error).message ?? e}`)
      }
    },

    async openProject(path) {
      const tabs = stash()
      const open = tabs.find((t) => t.project.path === path)
      if (open) return activate(tabs, open.id)
      try {
        const t = await tabFor(await backend.openProject(path))
        await activate([...tabs, t], t.id)
      } catch (e) {
        say(`Could not open the project: ${(e as Error).message ?? e}`)
        void get().refreshRecent()
      }
    },

    async openOpenedProject(project) {
      const tabs = stash()
      const open = tabs.find((t) => t.project.id === project.id)
      if (open) return activate(tabs, open.id)
      try {
        const t = await tabFor(project)
        await activate([...tabs, t], t.id)
      } catch (e) {
        say(`Could not open the project: ${(e as Error).message ?? e}`)
      }
    },

    async newProject(folder) {
      try {
        const p = await backend.createProject('Untitled project')
        if (folder) await backend.setProjectFolder(p.path, folder).catch(() => {})
        const t = await tabFor(p)
        await activate([...stash(), t], t.id)
      } catch (e) {
        say(`Could not create a project: ${(e as Error).message ?? e}`)
      }
    },

    async openFolder() {
      try {
        const path = await backend.pickFolder()
        if (path) await get().openProject(path)
      } catch (e) {
        say(String((e as Error).message ?? e))
      }
    },

    async newTab() {
      const tabs = stash()
      const cur = tabs.find((t) => t.id === get().activeId)
      if (!cur) return get().newProject()
      const pages = await backend.pages(cur.project.id)
      const taken = new Set(pages.map((p) => p.name))
      let n = pages.length + 1
      while (taken.has(`Page ${n}`)) n++
      const page = await backend.createPage(cur.project.id, `Page ${n}`)
      const t: Tab = { id: tabId(), project: cur.project, pageId: page.id, title: page.name, view: HOME_VIEW }
      await activate([...tabs, t], t.id)
    },

    beginClose(id) {
      // The tab bar animates the closed tab out on its own (useTabMotion), so the tab goes now and
      // its neighbour is active at once.
      if (id) void get().closeTab(id)
    },

    async closeTab(id) {
      const before = stash()
      const i = before.findIndex((t) => t.id === id)
      const gone = before[i]
      if (!gone) return
      const tabs = before.filter((t) => t.id !== id)
      if (id === get().activeId) {
        const next = tabs[Math.min(i, tabs.length - 1)] ?? null
        await activate(tabs, next?.id ?? null)
      } else {
        set({ tabs })
        persist()
      }
      await release(get().tabs, [gone.project])
    },

    async selectTab(id) {
      if (id === get().activeId) return
      await activate(stash(), id)
    },

    selectIndex(i) {
      const tabs = get().tabs
      // Ctrl+9 is always the last tab, as in browsers.
      const t = i >= 8 ? tabs[tabs.length - 1] : tabs[i]
      if (t) void get().selectTab(t.id)
    },

    cycle(dir) {
      const { tabs, activeId } = get()
      if (!tabs.length) return
      const i = tabs.findIndex((t) => t.id === activeId)
      const n = tabs[(i + dir + tabs.length) % tabs.length]
      if (n) void get().selectTab(n.id)
    },

    moveTab(from, to) {
      const tabs = [...get().tabs]
      const [t] = tabs.splice(from, 1)
      if (!t) return
      tabs.splice(Math.max(0, Math.min(tabs.length, to)), 0, t)
      set({ tabs })
      persist()
    },

    async goHome() {
      if (get().activeId === null) return
      await activate(stash(), null)
    },

    async pin(path, pinned) {
      await backend.pinProject(path, pinned)
      await get().refreshRecent()
    },

    async archive(path, archived) {
      await backend.archiveProject(path, archived)
      await get().refreshRecent()
    },

    async forget(path) {
      await backend.forgetProject(path)
      await get().refreshRecent()
    },

    async deleteProject(path) {
      for (const t of get().tabs.filter((x) => x.project.path === path)) await get().closeTab(t.id)
      try {
        const name = await backend.deleteProject(path)
        await get().refreshRecent()
        useDoc.getState().say(`Deleted ${name}. It is in the Recycle Bin if you need it back.`)
        return true
      } catch (e) {
        say(`Could not delete the project: ${(e as Error).message ?? e}`)
        await get().refreshRecent()
        return false
      }
    },

    async restoreBackup(file) {
      try {
        const p = await backend.restoreBackup(file)
        await get().refreshRecent()
        await get().openOpenedProject(p)
        useDoc.getState().say(`Restored ${p.name}`)
        return true
      } catch (e) {
        say(`Could not restore the backup: ${(e as Error).message ?? e}`)
        return false
      }
    },

    async createFolder(paths = []) {
      try {
        const f = await backend.createFolder(freshFolderName(get().folders.map((x) => x.name)))
        for (const p of paths) await backend.setProjectFolder(p, f.id)
        await get().refreshRecent()
        return f
      } catch (e) {
        say(`Could not make the folder: ${(e as Error).message ?? e}`)
        return null
      }
    },

    async renameFolder(id, name) {
      if (!name.trim()) return
      try {
        await backend.renameFolder(id, name)
      } catch (e) {
        say(`Could not rename the folder: ${(e as Error).message ?? e}`)
      }
      await get().refreshRecent()
    },

    async deleteFolder(id) {
      try {
        await backend.deleteFolder(id)
      } catch (e) {
        say(`Could not delete the folder: ${(e as Error).message ?? e}`)
      }
      await get().refreshRecent()
    },

    async fileProjects(paths, folder) {
      try {
        for (const p of paths) await backend.setProjectFolder(p, folder)
      } catch (e) {
        say(`Could not move the project: ${(e as Error).message ?? e}`)
      }
      await get().refreshRecent()
    },
  }
})

/** The active tab follows the Pages panel: its page and title track what the canvas shows. */
useDoc.subscribe((d, prev) => {
  if (d.pageId === prev.pageId && d.pages === prev.pages) return
  const ws = useWorkspace.getState()
  const t = ws.tabs.find((x) => x.id === ws.activeId)
  if (!t || !d.project || d.project.id !== t.project.id || !d.pageId) return
  const title = d.pages.find((p) => p.id === d.pageId)?.name ?? t.title
  if (t.pageId === d.pageId && t.title === title) return
  useWorkspace.setState({ tabs: ws.tabs.map((x) => (x.id === t.id ? { ...x, pageId: d.pageId, title } : x)) })
})
