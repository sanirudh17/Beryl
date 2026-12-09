// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The linked repo (D-167), in the Code tab: link a folder, see what Beryl read from it (frameworks,
 * styling, tokens, components), bring its tokens in, and decide what Beryl may do with it (run
 * its dev server, let agent turns change files). Agents do the rest through the repo tools.
 */

import { type ReactNode, useEffect, useRef, useState } from 'react'
import { commands, type DevStatus, type RepoChange_Serialize, type RepoSummary } from '../bindings'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, cx, SwitchRow, Tip } from '../ui/kit'
import { Section } from './fields'

/** A part of the repo section: a quiet label (with an optional control) over its rows. No box. */
function Sub({
  title,
  aside,
  children,
  data,
}: {
  title: string
  aside?: ReactNode
  children: ReactNode
  data?: string
}) {
  return (
    <div className="space-y-2.5 pt-5" data-group={data}>
      <div className="flex h-6 items-center justify-between gap-2">
        <p className="t-label text-ink-3">{title}</p>
        {aside}
      </div>
      {children}
    </div>
  )
}

/** How long it has run, in the largest unit that fits. */
function uptime(sec: number | null | undefined) {
  if (sec == null) return ''
  if (sec < 60) return `${Math.floor(sec)}s`
  if (sec < 3600) return `${Math.floor(sec / 60)}m`
  return `${Math.floor(sec / 3600)}h ${Math.floor((sec % 3600) / 60)}m`
}

/** The dev server: what runs, where, and its last lines; polled while the panel is open. */
function DevServer({
  project,
  link,
  onUpdate,
  onUrl,
}: {
  project: string
  link: RepoSummary['link']
  onUpdate: (patch: Partial<RepoSummary['link']>) => void
  onUrl: () => void
}) {
  const allowed = !!link.allowDev
  const url = link.devUrl ?? null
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
  const running = !!s?.reachable
  const starting = !!s?.running && !s.reachable
  const tone = running ? 'ok' : starting ? 'busy' : s?.exited ? 'stopped' : 'idle'
  const title = running
    ? s?.running
      ? 'Running'
      : 'Running outside Beryl'
    : starting
      ? 'Starting…'
      : s?.exited
        ? 'Stopped'
        : 'Not running'
  const detail = running
    ? (s?.url ?? url ?? '')
    : s?.exited
      ? s.exited
      : allowed
        ? 'Starts when an agent needs it'
        : 'Allow it below, or run it yourself'
  const lines = s?.log.slice(-40) ?? []
  const control = s?.running ? (
    <Button
      size="sm"
      variant="ghost"
      icon={I.stop}
      disabled={busy}
      onClick={() => void act(() => commands.devStop(project))}
    >
      Stop
    </Button>
  ) : s?.reachable ? null : (
    <Button
      size="sm"
      variant="ghost"
      icon={I.play}
      disabled={busy || !allowed}
      title={allowed ? undefined : 'Turn on “Let Beryl run it” first'}
      onClick={() => void act(() => commands.devStart(project))}
    >
      {busy ? 'Starting…' : 'Start'}
    </Button>
  )
  return (
    <Sub title="Dev server" data="dev" aside={control}>
      <div className="space-y-0.5" data-dev-server data-tone={tone}>
        <div className="flex min-w-0 items-center gap-2">
          <span
            aria-hidden
            data-tone={tone}
            className={cx('dev-dot size-2 shrink-0 rounded-full', starting && 'motion-safe:animate-pulse')}
          />
          <p className="t-secondary min-w-0 truncate">
            <span className="font-medium text-ink">{title}</span>
            {running && s?.uptime != null && <span className="text-ink-3"> · {uptime(s.uptime)}</span>}
          </p>
        </div>
        {!running && detail && <p className="pl-4 text-[11.5px] leading-[16px] text-ink-3">{detail}</p>}
      </div>
      <CmdField
        label="Command"
        prefix="$"
        value={link.devCommand ?? ''}
        placeholder="pnpm dev"
        onCommit={(v) => onUpdate({ devCommand: v })}
      />
      <CmdField
        label="URL"
        prefix={<I.link size={12} />}
        value={url ?? ''}
        placeholder="Found when it starts"
        onCommit={(v) => onUpdate({ devUrl: v })}
      />
      <SwitchRow
        label="Let Beryl run it"
        hint="Agents start it to preview the app."
        checked={allowed}
        onChange={(v) => onUpdate({ allowDev: v })}
      />
      {err && (
        <p role="alert" className="t-secondary text-danger">
          {err}
        </p>
      )}
      {lines.length > 0 && (
        <details className="group">
          <summary className="t-secondary flex cursor-pointer list-none items-center gap-1 text-ink-2 hover:text-ink">
            <I.chevronRight size={12} className="transition-transform motion group-open:rotate-90" />
            Output
            <span className="text-ink-3 tabular-nums">· {lines.length} lines</span>
          </summary>
          <pre className="repo-log mt-1.5 max-h-[200px] overflow-auto rounded-[8px] p-2.5 font-mono text-[10.5px] leading-[15px] whitespace-pre-wrap">
            {lines.join('\n')}
          </pre>
        </details>
      )}
    </Sub>
  )
}

/** A one-line monospace field for a command or an address, saved on Enter or blur. */
function CmdField({
  label,
  prefix,
  value,
  placeholder,
  onCommit,
}: {
  label: string
  prefix: ReactNode
  value: string
  placeholder: string
  onCommit: (v: string | null) => void
}) {
  const [draft, setDraft] = useState<string | null>(null)
  return (
    <label className="repo-field flex h-[30px] min-w-0 items-center gap-2 rounded-[7px] px-2.5">
      <span aria-hidden className="grid w-3 shrink-0 place-items-center font-mono text-[12px] text-ink-3">
        {prefix}
      </span>
      <input
        aria-label={label}
        spellCheck={false}
        className="h-full min-w-0 flex-1 truncate bg-transparent font-mono text-[11.5px] text-ink outline-none placeholder:font-sans placeholder:text-ink-3"
        value={draft ?? value}
        placeholder={placeholder}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur()
          if (e.key === 'Escape') setDraft(null)
        }}
        onBlur={(e) => {
          const v = e.currentTarget.value.trim()
          setDraft(null)
          if (v !== value) onCommit(v || null)
        }}
      />
    </label>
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
    <div className="space-y-1.5" data-repo-changes>
      <div className="flex h-6 items-center justify-between">
        <p className="t-secondary text-ink-2">Recent changes</p>
        {list.some((c) => !c.undone) && (
          <Button size="sm" variant="ghost" icon={I.restore} onClick={() => void undo(null)}>
            Undo latest
          </Button>
        )}
      </div>
      <ul className="repo-list overflow-hidden rounded-[8px]">
        {shown.map((c) => (
          <li key={c.id} className="group flex h-8 items-center gap-2 pr-1 pl-2.5" data-repo-change={c.id}>
            <span
              className={cx(
                'min-w-0 flex-1 truncate font-mono text-[11px]',
                c.undone ? 'text-ink-3 line-through' : 'text-ink',
              )}
              title={`${c.path} · ${c.by}`}
            >
              {c.path.split('/').slice(-2).join('/')}
            </span>
            <span className="shrink-0 font-mono text-[10.5px] tabular-nums">
              {c.kept ? (
                <span className="text-ink-3">kept</span>
              ) : c.created ? (
                <span className="text-success">new</span>
              ) : (
                <>
                  <span className="text-success">+{c.added}</span> <span className="text-danger">−{c.removed}</span>
                </>
              )}
            </span>
            {!c.undone && (
              <Button
                size="sm"
                variant="ghost"
                aria-label={`Undo ${c.path}`}
                icon={I.restore}
                onClick={() => c.id != null && void undo([c.id])}
              />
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
  const chips = [...repo.frameworks, ...repo.styling]
  const name = repo.name ?? (repo.link.path ?? '').split(/[\\/]/).pop()
  const parts = (repo.link.path ?? '').split(/[\\/]/).filter(Boolean)
  const where = parts.length > 2 ? `…/${parts.slice(-2).join('/')}` : (repo.link.path ?? '')
  const tokCount = repo.tokens ?? 0
  const compCount = repo.components ?? 0
  const facts = [
    ...chips,
    `${tokCount} ${tokCount === 1 ? 'token' : 'tokens'}`,
    `${compCount} ${compCount === 1 ? 'component' : 'components'}`,
  ].join(' · ')
  const readAgain = () =>
    void run(async () => {
      await commands.repoScan(project, true)
      setRepo(await commands.repoGet(project))
    })
  return (
    <Section
      title="Linked repo"
      action={
        <div className="flex items-center">
          <Tip label="Read the repo again">
            <Button
              size="sm"
              variant="ghost"
              icon={I.retry}
              aria-label="Read again"
              disabled={busy}
              onClick={readAgain}
            />
          </Tip>
          <Tip label="Unlink this repo">
            <Button
              size="sm"
              variant="ghost"
              icon={I.close}
              aria-label="Unlink"
              onClick={() =>
                void run(async () => {
                  await commands.repoUnlink(project)
                  setRepo(null)
                })
              }
            />
          </Tip>
        </div>
      }
    >
      <div data-repo>
        <div className="flex items-center gap-2.5">
          <span aria-hidden className="repo-mark grid size-8 shrink-0 place-items-center rounded-[8px]">
            <I.branch size={15} />
          </span>
          <div className="min-w-0 flex-1">
            <p className="t-body truncate font-medium text-ink" title={repo.link.path}>
              {name}
            </p>
            <p className="truncate font-mono text-[11px] leading-[14px] text-ink-3" title={repo.link.path}>
              {where}
            </p>
          </div>
        </div>
        <p className="t-secondary mt-2.5 text-ink-2">
          {facts}
          {repo.truncated ? ' · partly read' : ''}
        </p>
        {!!repo.tokens && (
          <Button
            size="sm"
            variant="secondary"
            className="mt-2.5"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                const r = await commands.repoImportTokens(project, null)
                setNote(
                  `Brought in ${r.imported.length} tokens${r.skipped.length ? `; ${r.skipped.length} skipped` : ''}.`,
                )
              })
            }
          >
            Bring in {repo.tokens} tokens
          </Button>
        )}
        {note && <p className="t-secondary mt-2 text-ink-2">{note}</p>}
        <DevServer
          project={project}
          link={repo.link}
          onUpdate={(patch) => void update(patch)}
          onUrl={() => void commands.repoGet(project).then(setRepo)}
        />
        <Sub title="Code changes" data="code">
          <SwitchRow
            label="Let agents change code"
            hint="Every change can be undone. Never .git."
            checked={!!repo.link.allowWrite}
            onChange={(v) => void update({ allowWrite: v })}
          />
          <CodeChanges project={project} />
        </Sub>
      </div>
    </Section>
  )
}
