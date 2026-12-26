// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Where documents live. In the app every call goes to the Rust engine, which owns the document
 * (D-003); the webview only sends ops and receives patches. Outside Tauri (browser preview,
 * Playwright) a small in-memory stand-in plays the engine's part so the canvas can be seen and
 * tested; it is never used by the app.
 */

import { Channel } from '@tauri-apps/api/core'
import { type BackupInfo, commands, type DesignSkill, type LibraryItem_Serialize } from '../bindings'
import { inTauri, useSettings } from '../state/settings'
import { previewBackend } from './preview'
import type { Box, DocPatch, NodeData, Op, OpsResult, PageInfo } from './types'

export interface OpenProject {
  id: string
  name: string
  path: string
}

export interface RecentItem {
  path: string
  name: string
  openedAt: number
  pinned: boolean
  /** False when the folder was moved or deleted. */
  exists: boolean
  /** A data: URL of the project's last thumbnail. */
  thumb: string | null
  /** The home-screen folder it is filed in (D-195). */
  folder: string | null
  /** In the home screen's Archive (D-221). */
  archived: boolean
  /** When its document last changed on disk (0.4.0); null when unknown. */
  editedAt?: number | null
}

/** A home-screen folder: Beryl's own grouping of projects; nothing on disk moves (D-195). */
export interface FolderItem {
  id: string
  name: string
}

export interface Version {
  id: string
  /** `auto` while working, `manual` when named, `restore` just before a restore. */
  kind: string
  ts: number
  label: string | null
}

/** A project backup (D-202): one `.berylbackup` file in Documents\Beryl\Backups. */
export interface BackupItem {
  file: string
  projectId: string
  name: string
  /** The project folder it was taken from. */
  path: string
  /** `auto`: daily, on open; `manual`: Back up now; `deleted`: the last copy of a deleted project. */
  kind: 'auto' | 'manual' | 'deleted'
  createdAt: number
  size: number
  /** The project it came from still exists (restoring then makes a copy). */
  originalExists: boolean
}

export interface DocBackend {
  /** Drops views left over from before a reload. */
  reset(): Promise<unknown>
  recent(): Promise<RecentItem[]>
  openProject(path: string): Promise<OpenProject>
  createProject(name: string): Promise<OpenProject>
  closeProject(id: string): Promise<unknown>
  pinProject(path: string, pinned: boolean): Promise<unknown>
  archiveProject(path: string, archived: boolean): Promise<unknown>
  forgetProject(path: string): Promise<unknown>
  folders(): Promise<FolderItem[]>
  createFolder(name: string): Promise<FolderItem>
  renameFolder(id: string, name: string): Promise<unknown>
  /** Its projects go back to the top level; none is deleted. */
  deleteFolder(id: string): Promise<unknown>
  /** Deletes a closed project's folder after keeping a backup of it. */
  /** Moves the project to the Recycle Bin; its name. */
  deleteProject(path: string): Promise<string>
  backups(): Promise<BackupItem[]>
  backupNow(path: string): Promise<BackupItem>
  /** Restores and opens: a deleted project where it was, otherwise a copy beside the original. */
  restoreBackup(file: string): Promise<OpenProject>
  removeBackup(file: string): Promise<unknown>
  revealBackups(): Promise<unknown>
  /** The system file picker for a backup; null when cancelled. */
  pickBackupFile(): Promise<string | null>
  /** Files a project in a folder, or takes it out with null. */
  setProjectFolder(path: string, folder: string | null): Promise<unknown>
  setThumbnail(project: string, png: Uint8Array): Promise<unknown>
  /** The system folder picker; null when cancelled. */
  pickFolder(): Promise<string | null>
  versions(project: string, page: string): Promise<Version[]>
  saveVersion(project: string, page: string, label: string | null, auto: boolean): Promise<Version>
  restoreVersion(project: string, id: string): Promise<unknown>
  pages(project: string): Promise<PageInfo[]>
  createPage(project: string, name: string): Promise<PageInfo>
  renamePage(project: string, page: string, name: string): Promise<unknown>
  deletePage(project: string, page: string): Promise<unknown>
  subscribe(project: string, page: string, onPatch: (p: DocPatch) => void): Promise<{ id: number; nodes: NodeData[] }>
  unsubscribe(project: string, id: number): Promise<unknown>
  applyOps(project: string, page: string, frame: string, ops: Op[]): Promise<OpsResult>
  createFrame(project: string, page: string, name: string | null, box: Box): Promise<string>
  updateFrame(project: string, page: string, id: string, box: Box, name?: string | null): Promise<unknown>
  deleteFrames(project: string, page: string, ids: string[]): Promise<unknown>
  /** Moves frames to another page; `links` counts prototype links that now cross pages. */
  moveFrames(project: string, page: string, to: string, ids: string[]): Promise<{ links: number }>
  /** A layer's HTML; `meta` keeps ids and names so a paste of it round-trips. */
  html(project: string, page: string, id: string, meta: boolean): Promise<string>
  undo(project: string, page: string): Promise<boolean>
  redo(project: string, page: string): Promise<boolean>
  /** The app-wide design library (D-200). */
  library(): Promise<LibraryItem_Serialize[]>
  /** Every skill an agent can read, bundled and from the library (the core ones are chosen from these). */
  designSkills(): Promise<DesignSkill[]>
  removeLibraryItem(id: string): Promise<unknown>
  updateLibraryItem(id: string): Promise<unknown>
}

function backupItem(b: BackupInfo): BackupItem {
  return {
    file: b.file,
    projectId: b.projectId,
    name: b.name,
    path: b.path,
    kind: b.kind,
    createdAt: b.createdAt ?? 0,
    size: b.size ?? 0,
    originalExists: b.originalExists,
  }
}

const tauriBackend: DocBackend = {
  reset: () => commands.docViewsReset(),
  recent: async () =>
    (await commands.projectRecent()).map((r) => ({
      path: r.path,
      name: r.name,
      openedAt: r.openedAt ?? 0,
      pinned: r.pinned,
      exists: r.exists,
      thumb: r.thumb ?? null,
      folder: r.folder ?? null,
      archived: r.archived ?? false,
    })),
  openProject: (path) => commands.projectOpen(path),
  // A folder chosen in Settings → Projects, or the default one in Documents.
  createProject: (name) => commands.projectCreate(useSettings.getState().settings.projectDir ?? null, name),
  closeProject: (id) => commands.projectClose(id),
  pinProject: (path, pinned) => commands.projectPin(path, pinned),
  archiveProject: (path, archived) => commands.projectArchive(path, archived),
  forgetProject: (path) => commands.projectForget(path),
  folders: async () => (await commands.projectFolders()).map((f) => ({ id: f.id, name: f.name })),
  createFolder: async (name) => {
    const f = await commands.folderCreate(name)
    return { id: f.id, name: f.name }
  },
  renameFolder: (id, name) => commands.folderRename(id, name),
  deleteFolder: (id) => commands.folderDelete(id),
  deleteProject: (path) => commands.projectDelete(path),
  backups: async () => (await commands.backupList()).map(backupItem),
  backupNow: async (path) => backupItem(await commands.backupCreate(path)),
  restoreBackup: (file) => commands.backupRestore(file),
  removeBackup: (file) => commands.backupRemove(file),
  revealBackups: () => commands.backupReveal(),
  pickBackupFile: () => commands.backupPickFile(),
  setProjectFolder: (path, folder) => commands.projectSetFolder(path, folder),
  setThumbnail: (project, png) => commands.projectSetThumbnail(project, [...png]),
  pickFolder: () => commands.projectPickFolder(),
  versions: async (project, page) =>
    // Turn cards keep their own bookmarks (kind `turn`); history shows saved and autosaved versions.
    (await commands.checkpointList(project, page))
      .filter((c) => c.kind !== 'turn')
      .map((c) => ({
        id: c.id,
        kind: c.kind,
        ts: c.ts ?? 0,
        label: c.label ?? null,
      })),
  saveVersion: async (project, page, label, auto) => {
    const c = await commands.checkpointCreate(project, page, label, auto)
    return { id: c.id, kind: c.kind, ts: c.ts ?? 0, label: c.label ?? null }
  },
  restoreVersion: (project, id) => commands.checkpointRestore(project, id),
  pages: (project) => commands.projectPages(project),
  createPage: (project, name) => commands.pageCreate(project, name),
  renamePage: (project, page, name) => commands.pageRename(project, page, name),
  deletePage: (project, page) => commands.pageDelete(project, page),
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
  moveFrames: (project, page, to, ids) => commands.framesMove(project, page, to, ids),
  html: (project, page, id, meta) => commands.docHtml(project, page, id, meta),
  undo: (project, page) => commands.docUndo(project, page),
  redo: (project, page) => commands.docRedo(project, page),
  library: () => commands.libraryList(),
  designSkills: () => commands.designSkills(),
  removeLibraryItem: (id) => commands.libraryRemove(id),
  updateLibraryItem: (id) => commands.libraryUpdate(id),
}

export const backend: DocBackend = inTauri ? tauriBackend : previewBackend
