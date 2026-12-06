// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Transient UI state: never persisted, never part of a document. Open files are tabs over
 * in-memory placeholders until step 2 gives each one a Rust-owned document.
 */

import { create } from 'zustand'

export type Tool = 'move' | 'hand' | 'frame' | 'rect' | 'ellipse' | 'pen' | 'text' | 'comment' | 'design'
export type LeftTab = 'pages' | 'layers' | 'assets' | 'code'
export type RightTab = 'design' | 'prototype' | 'code'
export type SettingsSection = 'appearance' | 'agents' | 'projects' | 'shortcuts' | 'about'

export const TOOLS: { id: Tool; key: string; label: string }[] = [
  { id: 'move', key: 'V', label: 'Move' },
  { id: 'hand', key: 'H', label: 'Hand' },
  { id: 'frame', key: 'F', label: 'Frame' },
  { id: 'rect', key: 'R', label: 'Rectangle' },
  { id: 'ellipse', key: 'O', label: 'Ellipse' },
  { id: 'pen', key: 'P', label: 'Pen' },
  { id: 'text', key: 'T', label: 'Text' },
  { id: 'comment', key: 'C', label: 'Comment' },
  { id: 'design', key: 'D', label: 'Design mode' },
]

export const ZOOM_MIN = 0.02
export const ZOOM_MAX = 64

export interface View {
  zoom: number
  panX: number
  panY: number
}

export interface OpenFile {
  id: string
  name: string
  project: string
  view: View
}

const HOME: View = { zoom: 1, panX: 0, panY: 0 }
let seq = 1
const newId = () => `f${Date.now().toString(36)}${(seq++).toString(36)}`

function nextName(files: OpenFile[]): string {
  const taken = new Set(files.map((f) => f.name))
  if (!taken.has('Untitled')) return 'Untitled'
  let n = 2
  while (taken.has(`Untitled ${n}`)) n++
  return `Untitled ${n}`
}

interface UiState {
  tool: Tool
  leftTab: LeftTab
  rightTab: RightTab
  settingsOpen: boolean
  settingsSection: SettingsSection
  paletteOpen: boolean
  showGrid: boolean
  showRulers: boolean
  /** A request typed on the empty canvas, carried into the agent dock. */
  draft: string

  project: string
  projects: string[]
  files: OpenFile[]
  activeId: string

  zoom: number
  panX: number
  panY: number

  setTool: (t: Tool) => void
  setLeftTab: (t: LeftTab) => void
  setRightTab: (t: RightTab) => void
  openSettings: (section?: SettingsSection) => void
  setSettingsOpen: (open: boolean) => void
  setSettingsSection: (s: SettingsSection) => void
  setPaletteOpen: (open: boolean) => void
  toggleGrid: () => void
  toggleRulers: () => void
  setDraft: (d: string) => void
  setView: (v: Partial<View>) => void

  newFile: () => void
  closeFile: (id: string) => void
  selectFile: (id: string) => void
  selectIndex: (i: number) => void
  moveFile: (from: number, to: number) => void
  newProject: () => void
  switchProject: (name: string) => void
}

const first: OpenFile = { id: newId(), name: 'Untitled', project: 'Untitled project', view: HOME }

export const useUi = create<UiState>((set, get) => {
  /** Saves the live view into the active tab before switching away. */
  const stash = (files: OpenFile[]) => {
    const { activeId, zoom, panX, panY } = get()
    return files.map((f) => (f.id === activeId ? { ...f, view: { zoom, panX, panY } } : f))
  }
  const activate = (files: OpenFile[], id: string) => {
    const f = files.find((x) => x.id === id) ?? files[0]
    if (!f) return
    set({ files, activeId: f.id, project: f.project, ...f.view })
  }

  return {
    tool: 'move',
    leftTab: 'layers',
    rightTab: 'design',
    settingsOpen: false,
    settingsSection: 'appearance',
    paletteOpen: false,
    showGrid: true,
    showRulers: false,
    draft: '',

    project: first.project,
    projects: [first.project],
    files: [first],
    activeId: first.id,

    ...HOME,

    setTool: (tool) => set({ tool }),
    setLeftTab: (leftTab) => set({ leftTab }),
    setRightTab: (rightTab) => set({ rightTab }),
    openSettings: (section) =>
      set((s) => ({ settingsOpen: true, paletteOpen: false, settingsSection: section ?? s.settingsSection })),
    setSettingsOpen: (settingsOpen) => set({ settingsOpen }),
    setSettingsSection: (settingsSection) => set({ settingsSection }),
    setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
    toggleGrid: () => set((s) => ({ showGrid: !s.showGrid })),
    toggleRulers: () => set((s) => ({ showRulers: !s.showRulers })),
    setDraft: (draft) => set({ draft }),
    setView: (v) =>
      set((s) => ({
        zoom: Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, v.zoom ?? s.zoom)),
        panX: v.panX ?? s.panX,
        panY: v.panY ?? s.panY,
      })),

    newFile: () => {
      const files = stash(get().files)
      const f: OpenFile = { id: newId(), name: nextName(files), project: get().project, view: HOME }
      activate([...files, f], f.id)
    },
    closeFile: (id) => {
      const { files: before, activeId, project } = get()
      const i = before.findIndex((f) => f.id === id)
      if (i < 0) return
      const files = stash(before).filter((f) => f.id !== id)
      if (files.length === 0) {
        const f: OpenFile = { id: newId(), name: 'Untitled', project, view: HOME }
        activate([f], f.id)
        return
      }
      if (id !== activeId) return set({ files })
      const next = files[Math.min(i, files.length - 1)]
      if (next) activate(files, next.id)
    },
    selectFile: (id) => {
      if (id === get().activeId) return
      activate(stash(get().files), id)
    },
    selectIndex: (i) => {
      const files = get().files
      // Ctrl+9 is always the last tab, as in browsers.
      const f = i >= 8 ? files[files.length - 1] : files[i]
      if (f) get().selectFile(f.id)
    },
    moveFile: (from, to) => {
      const files = [...get().files]
      const [f] = files.splice(from, 1)
      if (!f) return
      files.splice(Math.max(0, Math.min(files.length, to)), 0, f)
      set({ files })
    },
    newProject: () => {
      const { projects } = get()
      let n = projects.length + 1
      while (projects.includes(`Untitled project ${n}`)) n++
      const name = `Untitled project ${n}`
      const files = stash(get().files)
      const f: OpenFile = { id: newId(), name: 'Untitled', project: name, view: HOME }
      set({ projects: [name, ...projects] })
      activate([...files, f], f.id)
    },
    switchProject: (name) => {
      const files = stash(get().files)
      const existing = files.find((f) => f.project === name)
      if (existing) return activate(files, existing.id)
      const f: OpenFile = { id: newId(), name: 'Untitled', project: name, view: HOME }
      activate([...files, f], f.id)
    },
  }
})

export const activeFile = (s: UiState) => s.files.find((f) => f.id === s.activeId) ?? s.files[0]
