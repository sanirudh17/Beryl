// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Where documents live. In the app every call goes to the Rust engine, which owns the document
 * (D-003); the webview only sends ops and receives patches. Outside Tauri (browser preview,
 * Playwright) a small in-memory stand-in plays the engine's part so the canvas can be seen and
 * tested; it is never used by the app.
 */

import { Channel } from '@tauri-apps/api/core'
import { commands } from '../bindings'
import { inTauri } from '../state/settings'
import { previewBackend } from './preview'
import type { Box, DocPatch, NodeData, Op, OpsResult, PageInfo } from './types'

export interface OpenProject {
  id: string
  name: string
  path: string
}

export interface DocBackend {
  /** The project the editor opens on launch: the most recent one, or a new one. */
  openStartup(): Promise<OpenProject>
  pages(project: string): Promise<PageInfo[]>
  createPage(project: string, name: string): Promise<PageInfo>
  renamePage(project: string, page: string, name: string): Promise<unknown>
  subscribe(project: string, page: string, onPatch: (p: DocPatch) => void): Promise<{ id: number; nodes: NodeData[] }>
  unsubscribe(project: string, id: number): Promise<unknown>
  applyOps(project: string, page: string, frame: string, ops: Op[]): Promise<OpsResult>
  createFrame(project: string, page: string, name: string | null, box: Box): Promise<string>
  updateFrame(project: string, page: string, id: string, box: Box, name?: string | null): Promise<unknown>
  deleteFrames(project: string, page: string, ids: string[]): Promise<unknown>
  /** A layer's HTML; `meta` keeps ids and names so a paste of it round-trips. */
  html(project: string, page: string, id: string, meta: boolean): Promise<string>
  undo(project: string, page: string): Promise<boolean>
  redo(project: string, page: string): Promise<boolean>
}

const tauriBackend: DocBackend = {
  async openStartup() {
    // Views from before a reload are dead; drop them before opening new ones.
    await commands.docViewsReset()
    const recent = await commands.projectRecent()
    for (const r of recent) {
      try {
        return await commands.projectOpen(r.path)
      } catch {
        // Moved or deleted since: try the next one.
      }
    }
    return commands.projectCreate(null, 'Untitled project')
  },
  pages: (project) => commands.projectPages(project),
  createPage: (project, name) => commands.pageCreate(project, name),
  renamePage: (project, page, name) => commands.pageRename(project, page, name),
  async subscribe(project, page, onPatch) {
    const ch = new Channel<DocPatch>()
    ch.onmessage = onPatch
    // The channel's type is the patch as the engine deserializes it; the webview only reads it.
    return commands.docSubscribe(project, page, ch as never)
  },
  unsubscribe: (project, id) => commands.docUnsubscribe(project, id),
  applyOps: (project, page, frame, ops) => commands.docApplyOps(project, page, { frame, ops }),
  createFrame: (project, page, name, box) => commands.frameCreate(project, page, name, box),
  updateFrame: (project, page, id, box, name) => commands.frameUpdate(project, page, id, box, name ?? null),
  deleteFrames: (project, page, ids) => commands.framesDelete(project, page, ids),
  html: (project, page, id, meta) => commands.docHtml(project, page, id, meta),
  undo: (project, page) => commands.docUndo(project, page),
  redo: (project, page) => commands.docRedo(project, page),
}

export const backend: DocBackend = inTauri ? tauriBackend : previewBackend
