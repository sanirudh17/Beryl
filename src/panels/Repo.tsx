// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The linked repo (D-167), in the Code tab: link a folder, see what Beryl read from it (frameworks,
 * styling, tokens, components), bring its tokens in, and decide what Beryl may do with it (run
 * its dev server, let agent turns change files). Agents do the rest through the repo tools.
 */

import { useEffect, useRef, useState } from 'react'
import { commands, type DevStatus, type RepoChange_Serialize, type RepoSummary } from '../bindings'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button } from '../ui/kit'
import { Section, TextField } from './fields'

function Consent({
  label,
  hint,
  on,
  onChange,
}: {
  label: string
  hint: string
  on: boolean
  onChange: (v: boolean) => void
}) {
  return (
    <label className="flex cursor-pointer items-start gap-2 py-1">
      <input type="checkbox" checked={on} onChange={(e) => onChange(e.currentTarget.checked)} className="mt-[3px]" />
      <span className="min-w-0">
        <span className="t-body block text-ink">{label}</span>
        <span className="t-secondary block text-ink-3">{hint}</span>
      </span>
    </label>
  )
}

/** The dev server: what runs, where, and its last lines; polled while the panel is open. */
function DevServer({
  project,
  allowed,
  url,
  onUrl,
}: {
  project: string
  allowed: boolean
  url: string | null
  onUrl: () => void
}) {
  const [s, setS] = useState<DevStatus | null>(null)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  useEffect(() => {
    let gone = false
    const tick = () => void commands.devStatus(project).then((v) => !gone && setS(v))
    tick()
    const t = setInterval(tick, 2000)
    return () => {
      gone = true
      clearInterval(t)
    }
  }, [project])
  // The address the server printed is saved on the link: show it in the URL field.
  const found = s?.reachable && s.running ? s.url : null
  const asked = useRef<string | null>(null)
  useEffect(() => {
    if (found && found !== url && asked.current !== found) {
      asked.current = found
      onUrl()
    }
  }, [found, url, onUrl])
  const act = async (f: () => Promise<DevStatus>) => {
    setBusy(true)
    setErr(null)
    try {
      setS(await f())
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(false)
    }
  }
  const state = s?.running
    ? s.reachable
      ? `Running at ${s.url}`
      : 'Starting…'
    : s?.reachable
      ? `Running at ${s.url} (not started by Beryl)`
      : s?.exited
        ? `Stopped: ${s.exited}`
        : 'Not running'
  return (
    <div className="space-y-1.5" data-dev-server>
      <div className="flex items-center gap-2">
        <span
          aria-hidden
          className="size-1.5 shrink-0 rounded-full"
          style={{ background: s?.reachable ? 'var(--success, #16a34a)' : 'var(--ink-4, #888)' }}
        />
        <p className="t-secondary min-w-0 flex-1 truncate text-ink-2" title={state}>
          {state}
        </p>
        {s?.running ? (
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => void act(() => commands.devStop(project))}>
            Stop
          </Button>
        ) : (
          !s?.reachable && (
            <Button
              size="sm"
              variant="secondary"
              disabled={busy || !allowed}
              onClick={() => void act(() => commands.devStart(project))}
            >
              {busy ? 'Starting…' : 'Start'}
            </Button>
          )
        )}
      </div>
      {err && <p className="t-secondary text-ink-2">{err}</p>}
      {s && s.log.length > 0 && (
        <details>
          <summary className="t-secondary cursor-pointer text-ink-3">Output</summary>
          <pre className="mt-1 max-h-[180px] overflow-auto rounded-control bg-surface-2 p-2 font-mono text-[10.5px] leading-[15px] whitespace-pre-wrap text-ink-2">
            {s.log.slice(-40).join('\n')}
          </pre>
        </details>
      )}
    </div>
  )
}

/** Files agents wrote in the repo (D-171), newest first, each with Undo. */
function CodeChanges({ project }: { project: string }) {
  const [list, setList] = useState<RepoChange_Serialize[]>([])
  const [note, setNote] = useState<string | null>(null)
  useEffect(() => {
    let gone = false
    const tick = () => void commands.repoChanges(project).then((v) => !gone && setList(v))
    tick()
    const t = setInterval(tick, 3000)
    return () => {
      gone = true
      clearInterval(t)
    }
  }, [project])
  const shown = list.slice(0, 8)
  if (shown.length === 0) return null
  const undo = async (ids: number[] | null) => {
    try {
      const r = await commands.repoUndo(project, ids)
      const done = r.restored.length + r.deleted.length
      setNote(
        `${done ? `Undid ${done} file${done === 1 ? '' : 's'}.` : 'Nothing undone.'}${
          r.kept.length ? ` Kept ${r.kept.map(([p, why]) => `${p} (${why})`).join(', ')}.` : ''
        }`,
      )
      setList(await commands.repoChanges(project))
    } catch (e) {
      setNote(String(e))
    }
  }
  return (
    <div className="space-y-1" data-repo-changes>
      <div className="flex items-center justify-between">
        <p className="t-secondary text-ink-2">Code changes</p>
        {list.some((c) => !c.undone) && (
          <Button size="sm" variant="ghost" onClick={() => void undo(null)}>
            Undo latest
          </Button>
        )}
      </div>
      <ul className="space-y-0.5">
        {shown.map((c) => (
          <li key={c.id} className="flex items-center gap-2" data-repo-change={c.id}>
            <span
              className={`t-secondary min-w-0 flex-1 truncate font-mono ${c.undone ? 'text-ink-3 line-through' : 'text-ink'}`}
              title={`${c.path} · ${c.by}`}
            >
              {c.path.split('/').slice(-2).join('/')}
            </span>
            <span className="t-secondary shrink-0 text-ink-3 tabular-nums">
              {c.kept ? 'kept' : c.created ? 'new' : `+${c.added} −${c.removed}`}
            </span>
            {!c.undone && (
              <Button size="sm" variant="ghost" onClick={() => c.id != null && void undo([c.id])}>
                Undo
              </Button>
            )}
          </li>
        ))}
      </ul>
      {note && <p className="t-secondary text-ink-2">{note}</p>}
    </div>
  )
}

export function RepoSection() {
  const project = useDoc((s) => s.project?.id)
  const [repo, setRepo] = useState<RepoSummary | null>(null)
  const [note, setNote] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    setRepo(null)
    setNote(null)
    if (project && inTauri) void commands.repoGet(project).then(setRepo, (e) => setNote(String(e)))
  }, [project])

  if (!project) return null
  const run = async (f: () => Promise<unknown>) => {
    setBusy(true)
    try {
      await f()
    } catch (e) {
      setNote(String(e))
    } finally {
      setBusy(false)
    }
  }
  const link = () =>
    run(async () => {
      const path = await commands.projectPickFolder()
      if (path) setRepo(await commands.repoLink(project, path))
      setNote(null)
    })
  const update = (patch: Partial<RepoSummary['link']>) =>
    repo &&
    run(async () => {
      const l = { ...repo.link, ...patch }
      // Shown at once; the saved link replaces it (or the old one comes back on an error).
      setRepo({ ...repo, link: l })
      try {
        const saved = await commands.repoUpdate(
          project,
          l.devCommand ?? null,
          l.devUrl ?? null,
          !!l.allowDev,
          !!l.allowWrite,
        )
        setRepo({ ...repo, link: saved })
      } catch (e) {
        setRepo(repo)
        throw e
      }
    })

  if (!inTauri)
    return (
      <Section title="Linked repo">
        <p className="t-secondary text-ink-3">Linking a code repo needs the desktop app.</p>
      </Section>
    )
  if (!repo)
    return (
      <Section title="Linked repo">
        <p className="t-secondary mb-3 text-ink-3">
          Link this project to a code repo on this computer. Agents then read its components and tokens, and can
          preview, pull from and push to the running app when you allow it.
        </p>
        <Button size="sm" variant="secondary" icon={I.folder} disabled={busy} onClick={() => void link()}>
          Link a repo…
        </Button>
        {note && <p className="t-secondary mt-2 text-ink-2">{note}</p>}
      </Section>
    )
  const facts = [...repo.frameworks, ...repo.styling].join(' · ')
  return (
    <Section
      title="Linked repo"
      action={
        <Button
          size="sm"
          variant="ghost"
          onClick={() =>
            void run(async () => {
              await commands.repoUnlink(project)
              setRepo(null)
            })
          }
        >
          Unlink
        </Button>
      }
    >
      <div className="space-y-3" data-repo>
        <div>
          <p className="t-body truncate text-ink" title={repo.link.path}>
            {repo.name ?? (repo.link.path ?? '').split(/[\\/]/).pop()}
          </p>
          <p className="t-secondary truncate text-ink-3" title={repo.link.path}>
            {repo.link.path}
          </p>
          {facts && <p className="t-secondary mt-1 text-ink-2">{facts}</p>}
          <p className="t-secondary text-ink-2">
            {repo.tokens} tokens · {repo.components} components{repo.truncated ? ' · large repo, partly read' : ''}
          </p>
        </div>
        <div className="flex flex-wrap gap-1.5">
          <Button
            size="sm"
            variant="secondary"
            disabled={busy || repo.tokens === 0}
            onClick={() =>
              void run(async () => {
                const r = await commands.repoImportTokens(project, null)
                setNote(
                  `Brought in ${r.imported.length} tokens${r.skipped.length ? `; ${r.skipped.length} skipped` : ''}.`,
                )
              })
            }
          >
            Bring in tokens
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                await commands.repoScan(project, true)
                setRepo(await commands.repoGet(project))
              })
            }
          >
            Read again
          </Button>
        </div>
        <TextField
          label="Dev"
          value={repo.link.devCommand ?? ''}
          placeholder="pnpm dev"
          onCommit={(v) => void update({ devCommand: v })}
        />
        <TextField
          label="URL"
          value={repo.link.devUrl ?? ''}
          placeholder="Found when the server starts"
          onCommit={(v) => void update({ devUrl: v })}
        />
        <div>
          <Consent
            label="Run the dev server"
            hint="Beryl may start the command above to preview the app."
            on={!!repo.link.allowDev}
            onChange={(v) => void update({ allowDev: v })}
          />
          <Consent
            label="Let agents change code"
            hint="Each turn's file changes can be undone. Beryl never touches .git."
            on={!!repo.link.allowWrite}
            onChange={(v) => void update({ allowWrite: v })}
          />
        </div>
        <DevServer
          project={project}
          allowed={!!repo.link.allowDev}
          url={repo.link.devUrl ?? null}
          onUrl={() => void commands.repoGet(project).then(setRepo)}
        />
        <CodeChanges project={project} />
        {note && <p className="t-secondary text-ink-2">{note}</p>}
      </div>
    </Section>
  )
}
