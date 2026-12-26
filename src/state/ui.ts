// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Transient UI state: never persisted, never part of a document. Tabs and projects live in
 * workspace.ts.
 */

import { create } from 'zustand'

export type Tool = 'move' | 'scale' | 'hand' | 'frame' | 'rect' | 'ellipse' | 'pen' | 'text' | 'comment' | 'design'
export type LeftTab = 'pages' | 'layers' | 'assets' | 'brief'
export type RightTab = 'design' | 'prototype' | 'code'
export type SettingsSection = 'appearance' | 'agents' | 'connect' | 'library' | 'projects' | 'shortcuts' | 'about'

export const TOOLS: { id: Tool; key: string; label: string }[] = [
  { id: 'move', key: 'V', label: 'Move' },
  { id: 'scale', key: 'K', label: 'Scale' },
  { id: 'hand', key: 'H', label: 'Hand' },
  { id: 'frame', key: 'A', label: 'Frame' },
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

interface UiState {
  tool: Tool
  leftTab: LeftTab
  /** The frame whose working controls respond to the pointer and keyboard (D-158). */
  liveFrame: string | null
  /** The vector whose anchors are being edited (D-161). */
  pathEditing: string | null
  /** The breakpoint the inspector edits (a screen width), or null for the base styles (D-162). */
  breakpoint: number | null
  setBreakpoint: (w: number | null) => void
  setPathEditing: (id: string | null) => void
  rightTab: RightTab
  settingsOpen: boolean
  settingsSection: SettingsSection
  paletteOpen: boolean
  showGrid: boolean
  /** Frames and freely placed layers keep to the grid as they move (off by default). */
  snapGrid: boolean
  showRulers: boolean
  /** A request typed on the empty canvas, carried into the agent dock. */
  draft: string
  /** Bumped to have the dock send its draft as soon as it can (Settings → Library's paste box). */
  draftSend: number

  zoom: number
  panX: number
  panY: number

  setTool: (t: Tool) => void
  setLeftTab: (t: LeftTab) => void
  setLiveFrame: (id: string | null) => void
  setRightTab: (t: RightTab) => void
  openSettings: (section?: SettingsSection) => void
  setSettingsOpen: (open: boolean) => void
  setSettingsSection: (s: SettingsSection) => void
  setPaletteOpen: (open: boolean) => void
  toggleGrid: () => void
  toggleSnapGrid: () => void
  toggleRulers: () => void
  setDraft: (d: string) => void
  /** Puts `text` in the dock's composer and sends it with the dock's agent. */
  sendToDock: (text: string) => void
  setView: (v: Partial<View>) => void
}

export const useUi = create<UiState>((set) => {
  return {
    tool: 'move',
    leftTab: 'layers',
    rightTab: 'design',
    settingsOpen: false,
    settingsSection: 'appearance',
    paletteOpen: false,
    showGrid: true,
    snapGrid: false,
    showRulers: false,
    draft: '',
    draftSend: 0,

    zoom: 1,
    panX: 0,
    panY: 0,

    // The frame tool's sizes live in the Design tab, so picking it brings that tab up.
    setTool: (tool) => set(tool === 'frame' ? { tool, rightTab: 'design' } : { tool }),
    setLeftTab: (leftTab) => set({ leftTab }),
    liveFrame: null,
    pathEditing: null,
    breakpoint: null,
    setBreakpoint: (breakpoint) => set({ breakpoint }),
    setPathEditing: (pathEditing) => set({ pathEditing }),
    setLiveFrame: (liveFrame) => set({ liveFrame }),
    setRightTab: (rightTab) => set({ rightTab }),
    openSettings: (section) =>
      set((s) => ({ settingsOpen: true, paletteOpen: false, settingsSection: section ?? s.settingsSection })),
    setSettingsOpen: (settingsOpen) => set({ settingsOpen }),
    setSettingsSection: (settingsSection) => set({ settingsSection }),
    setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
    toggleGrid: () => set((s) => ({ showGrid: !s.showGrid })),
    toggleSnapGrid: () => set((s) => ({ snapGrid: !s.snapGrid })),
    toggleRulers: () => set((s) => ({ showRulers: !s.showRulers })),
    setDraft: (draft) => set({ draft }),
    sendToDock: (draft) => set((s) => ({ draft, draftSend: s.draftSend + 1 })),
    setView: (v) =>
      set((s) => ({
        zoom: Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, v.zoom ?? s.zoom)),
        panX: v.panX ?? s.panX,
        panY: v.panY ?? s.panY,
      })),
  }
})
