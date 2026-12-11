// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Backups (D-202). Beryl keeps a copy of each project the first time it opens each day (the
 * newest three), one whenever the person picks Back up now, and the last copy of every project
 * they delete. This dialog lists them and restores one: a deleted project goes back where it
 * was; a backup of a project that still exists opens as a copy beside it, so nothing is lost.
 * The confirmation for Delete project lives here too.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { useEffect, useMemo, useState } from 'react'
import { create } from 'zustand'
import type { RecentItem } from '../doc/backend'
import { type BackupItem, backend } from '../doc/backend'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { useWorkspace } from '../state/workspace'
import { I } from '../ui/icons'
import { Button, cx } from '../ui/kit'

export const useBackups = create<{
  open: boolean
  /** The project waiting on "Delete project?" */
  deleting: RecentItem | null
  show: () => void
  close: () => void
  askDelete: (p: RecentItem | null) => void
}>((set) => ({
  open: false,
  deleting: null,
  show: () => set({ open: true }),
  close: () => set({ open: false }),
  askDelete: (p) => set({ deleting: p }),
}))

/** "1.2 MB", "640 KB". */
export function bytes(n: number): string {
  if (n >= 1024 * 1024 * 1024) return `${(n / 1024 / 1024 / 1024).toFixed(1)} GB`
  if (n >= 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`
  return `${Math.max(1, Math.round(n / 1024))} KB`
}

const when = (ts: number) =>
  new Date(ts).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })

const KIND: Record<BackupItem['kind'], string> = { auto: 'Daily', manual: 'Saved', deleted: 'Deleted' }

/** Backups grouped by project, newest project first; deleted ones are kept apart. */
export function groupBackups(list: BackupItem[]) {
  const deleted = list.filter((b) => b.kind === 'deleted')
  const groups = new Map<string, BackupItem[]>()
  for (const b of list) if (b.kind !== 'deleted') groups.set(b.projectId, [...(groups.get(b.projectId) ?? []), b])
  return { deleted, groups: [...groups.values()] }
}

function Row({
  b,
  busy,
  onRestore,
  onRemove,
}: {
  b: BackupItem
  busy: boolean
  onRestore: () => void
  onRemove?: () => void
}) {
  const [confirm, setConfirm] = useState(false)
  return (
    <li className="flex min-h-12 items-center gap-3 px-2 py-1.5" data-backup={b.kind}>
      <span className="icon-tile shrink-0" style={{ width: 30, height: 30 }}>
        {b.kind === 'deleted' ? <I.trash size={15} /> : <I.backup size={15} />}
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        {b.kind === 'deleted' && <span className="t-body truncate font-medium text-ink">{b.name}</span>}
        <span className={cx('t-secondary truncate', b.kind === 'deleted' ? 'text-ink-3' : 'text-ink-2')}>
          {KIND[b.kind]} · {when(b.createdAt)} · {bytes(b.size)}
        </span>
      </span>
      {confirm ? (
        <>
          <Button size="sm" variant="ghost" onClick={() => setConfirm(false)}>
            Keep
          </Button>
          <Button
            size="sm"
            variant="ghost"
            className="text-danger hover:text-danger"
            disabled={busy}
            onClick={onRemove}
          >
            Delete forever
          </Button>
        </>
      ) : (
        <>
          <Button
            size="sm"
            variant="secondary"
            icon={I.restore}
            disabled={busy}
            onClick={onRestore}
            aria-label={`Restore ${b.name} from ${when(b.createdAt)}`}
          >
            {b.originalExists ? 'Restore a copy' : 'Restore'}
          </Button>
          {onRemove && (
            <Button
              size="sm"
              variant="ghost"
              icon={I.trash}
              aria-label={`Delete the backup of ${b.name} forever`}
              onClick={() => setConfirm(true)}
            />
          )}
        </>
      )}
    </li>
  )
}

export function BackupsDialog() {
  const { open, close } = useBackups()
  const [list, setList] = useState<BackupItem[] | null>(null)
  const [busy, setBusy] = useState(false)
  const { restoreBackup } = useWorkspace.getState()

  const load = () =>
    backend
      .backups()
      .then(setList)
      .catch((e) => {
        setList([])
        useDoc.getState().say(`Could not read the backups: ${(e as Error).message ?? e}`, 'error')
      })
  // biome-ignore lint/correctness/useExhaustiveDependencies: reload each time the dialog opens
  useEffect(() => {
    if (open) void load()
  }, [open])

  const { deleted, groups } = useMemo(() => groupBackups(list ?? []), [list])

  const restore = async (file: string) => {
    setBusy(true)
    const ok = await restoreBackup(file)
    setBusy(false)
    if (ok) close()
    else void load()
  }
  const remove = async (file: string) => {
    setBusy(true)
    try {
      await backend.removeBackup(file)
    } catch (e) {
      useDoc.getState().say(`Could not delete the backup: ${(e as Error).message ?? e}`, 'error')
    }
    setBusy(false)
    void load()
  }
  const fromFile = async () => {
    const f = await backend.pickBackupFile()
    if (f) await restore(f)
  }

  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && !busy && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.32)]" />
        <Dialog.Content
          data-backups
          className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 flex max-h-[min(640px,calc(100vh-96px))] w-[min(560px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-dialog text-ink outline-none"
        >
          <div className="flex items-center justify-between gap-3 px-5 pt-4 pb-1">
            <Dialog.Title className="t-dialog-title">Backups</Dialog.Title>
            <Dialog.Close asChild>
              <Button variant="ghost" size="sm" icon={I.close} aria-label="Close" disabled={busy} />
            </Dialog.Close>
          </div>
          <Dialog.Description className="t-secondary px-5 text-ink-3">
            Beryl copies each project the first time you open it each day and keeps the newest three. A project you
            delete stays here until you delete its backup.
          </Dialog.Description>

          <div className="mt-3 min-h-0 flex-1 overflow-y-auto px-3 pb-3">
            {list === null ? (
              <p className="t-secondary flex items-center gap-2 px-2 py-6 text-ink-3">
                <I.spinner size={13} className="animate-spin" /> Reading backups…
              </p>
            ) : list.length === 0 ? (
              <div className="flex flex-col items-center gap-2 px-6 py-10 text-center">
                <span className="icon-tile" style={{ width: 44, height: 44 }}>
                  <I.backups size={20} />
                </span>
                <p className="t-body font-medium text-ink">No backups yet</p>
                <p className="t-secondary max-w-[40ch] text-ink-2">
                  Open a project and Beryl backs it up in the background. Back up now, in a project’s menu, makes one at
                  any time.
                </p>
              </div>
            ) : (
              <>
                {deleted.length > 0 && (
                  <section aria-label="Deleted projects" className="mt-1">
                    <h3 className="t-label px-2 pt-2 pb-1 text-ink-2">Deleted projects · {deleted.length}</h3>
                    <ul className="flex flex-col">
                      {deleted.map((b) => (
                        <Row
                          key={b.file}
                          b={b}
                          busy={busy}
                          onRestore={() => void restore(b.file)}
                          onRemove={() => void remove(b.file)}
                        />
                      ))}
                    </ul>
                  </section>
                )}
                {groups.map((g) => {
                  const first = g[0]
                  if (!first) return null
                  return (
                    <section key={first.projectId} aria-label={first.name} className="mt-2">
                      <h3 className="t-label flex items-center gap-2 px-2 pt-2 pb-1 text-ink">
                        <span className="truncate">{first.name}</span>
                        {!first.originalExists && <span className="t-secondary text-ink-3">· moved or deleted</span>}
                      </h3>
                      <ul className="flex flex-col">
                        {g.map((b) => (
                          <Row
                            key={b.file}
                            b={b}
                            busy={busy}
                            onRestore={() => void restore(b.file)}
                            onRemove={b.kind === 'manual' ? () => void remove(b.file) : undefined}
                          />
                        ))}
                      </ul>
                    </section>
                  )
                })}
              </>
            )}
          </div>

          <div className="flex items-center gap-2 border-t border-[var(--hairline)] px-5 py-3">
            {inTauri && (
              <>
                <Button size="sm" variant="ghost" icon={I.folderOpen} onClick={() => void backend.revealBackups()}>
                  Open folder
                </Button>
                <Button size="sm" variant="ghost" icon={I.backups} disabled={busy} onClick={() => void fromFile()}>
                  Restore from file…
                </Button>
              </>
            )}
            <span className="flex-1" />
            {busy && <I.spinner size={14} className="animate-spin text-ink-3" />}
            <Dialog.Close asChild>
              <Button size="sm" variant="ink" disabled={busy}>
                Done
              </Button>
            </Dialog.Close>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

/** "Delete Brand site?" The folder goes; a backup stays in Backups. */
export function DeleteProjectDialog() {
  const { deleting, askDelete } = useBackups()
  const [busy, setBusy] = useState(false)
  const run = async () => {
    if (!deleting) return
    setBusy(true)
    await useWorkspace.getState().deleteProject(deleting.path)
    setBusy(false)
    askDelete(null)
  }
  return (
    <Dialog.Root open={!!deleting} onOpenChange={(o) => !o && !busy && askDelete(null)}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.32)]" />
        <Dialog.Content
          data-delete-project
          role="alertdialog"
          className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 w-[min(420px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-dialog text-ink outline-none"
        >
          <div className="px-5 pt-4">
            <Dialog.Title className="t-dialog-title">Delete {deleting?.name}?</Dialog.Title>
            <Dialog.Description className="t-secondary mt-1.5 text-ink-2">
              Its folder is removed from this computer. Beryl keeps a backup first, so you can bring it back from
              Backups on the Projects screen.
            </Dialog.Description>
          </div>
          <div className="mt-5 flex items-center justify-end gap-2 border-t border-[var(--hairline)] px-5 py-3">
            <Dialog.Close asChild>
              <Button size="sm" variant="ghost" disabled={busy}>
                Cancel
              </Button>
            </Dialog.Close>
            <Button
              size="sm"
              variant="ink"
              icon={busy ? I.spinner : I.trash}
              disabled={busy}
              onClick={() => void run()}
            >
              {busy ? 'Backing up…' : 'Delete project'}
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
