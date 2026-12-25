// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The linked repo (D-167), in the Code tab: cleanly separated sections with generous vertical
 * rhythm — Linked repo identity & token sync, Dev server controls & fields, and Code changes
 * with per-file undo. No nested cards, quiet editorial spacing across solid and glass surfaces.
 */

import { type ReactNode, useCallback, useEffect, useRef, useState } from 'react'
import { commands, type DesignRepo, type DevStatus, type RepoChange_Serialize, type RepoSummary } from '../bindings'
import { useDoc } from '../doc/store'
import { useRepoCompare } from '../drafts/CompareRepo'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, cx, SwitchRow, Tip } from '../ui/kit'
import { Choice } from './fields'
import { LiveFiles, useLiveOn } from './LiveFiles'

/** One full-bleed section of the Code inspector, separated cleanly by the parent divide-y. */
function Block({
  title,
  action,
  data,
  children,
}: {
  title: string
  action?: ReactNode
  data?: string
  children: ReactNode
}) {
  return (
    <section className="px-4 py-5" data-group={data}>
      <div className="mb-3.5 flex h-6 items-center justify-between gap-2">
        <h3 className="t-label font-medium text-ink-2">{title}</h3>
        {action}
      </div>
      <div className="space-y-4">{children}</div>
    </section>
  )
}

/** How long it has run, in the largest unit that fits. */
function uptime(sec: number | null | undefined) {
  if (sec == null) return ''
  if (sec < 60) return `${Math.floor(sec)}s`
  if (sec < 3600) return `${Math.floor(sec / 60)}m`
  return `${Math.floor(sec / 3600)}h ${Math.floor((sec % 3600) / 60)}m`
}

/** A labelled one-line monospace field for a command or URL, saved on Enter or blur. */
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
    <div className="space-y-1.5">
      <span className="block text-[11px] leading-[14px] font-medium text-ink-2">{label}</span>
      <label className="repo-field flex h-8 min-w-0 items-center gap-2 rounded-control px-2.5">
        <span aria-hidden className="grid w-3.5 shrink-0 place-items-center font-mono text-[12px] text-ink-3">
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
    </div>
  )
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
        ? 'Starts when an agent previews the app'
        : 'Enable below, or start it in your terminal'
  const lines = s?.log.slice(-40) ?? []
  const control = s?.running ? (
    <Button
      size="sm"
      variant="secondary"
      icon={I.stop}
      disabled={busy}
      onClick={() => void act(() => commands.devStop(project))}
    >
      Stop
    </Button>
  ) : s?.reachable ? null : (
    <Button
      size="sm"
      variant="secondary"
      icon={I.play}
      disabled={busy || !allowed}
      title={allowed ? undefined : 'Turn on “Let Beryl run it” first'}
      onClick={() => void act(() => commands.devStart(project))}
    >
      {busy ? 'Starting…' : 'Start'}
    </Button>
  )
  return (
    <Block title="Dev server" data="dev" action={control}>
      <div className="space-y-1" data-dev-server data-tone={tone}>
        <div className="flex min-w-0 items-center gap-2">
          <span
            aria-hidden
            data-tone={tone}
            className={cx('dev-dot size-2 shrink-0 rounded-full', starting && 'motion-safe:animate-pulse')}
          />
          <p className="t-body min-w-0 truncate font-medium text-ink">
            {title}
            {running && s?.uptime != null && <span className="font-normal text-ink-2"> · {uptime(s.uptime)}</span>}
          </p>
        </div>
        {detail && <p className="pl-4 text-[11.5px] leading-[16px] text-ink-2">{detail}</p>}
      </div>

      <div className="space-y-3">
        <CmdField
          label="Command"
          prefix="$"
          value={link.devCommand ?? ''}
          placeholder="pnpm dev"
          onCommit={(v) => onUpdate({ devCommand: v })}
        />
        <CmdField
          label="Address"
          prefix={<I.link size={12} />}
          value={url ?? ''}
          placeholder="Detected when running"
          onCommit={(v) => onUpdate({ devUrl: v })}
        />
      </div>

      <div className="pt-0.5">
        <SwitchRow
          label="Let Beryl run it"
          hint="Agents start it to preview the app."
          checked={allowed}
          onChange={(v) => onUpdate({ allowDev: v })}
        />
      </div>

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
          <pre className="repo-log mt-2 max-h-[200px] overflow-auto rounded-[8px] p-2.5 font-mono text-[10.5px] leading-[15px] whitespace-pre-wrap">
            {lines.join('\n')}
          </pre>
        </details>
      )}
    </Block>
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
    <div className="space-y-2 pt-1" data-repo-changes>
      <div className="flex h-6 items-center justify-between">
        <p className="t-secondary font-medium text-ink-2">Recent changes</p>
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

/** The design as files in the repo (D-250): save it, or look at the canvas beside a branch. */
function DesignFiles({ project }: { project: string }) {
  const [s, setS] = useState<DesignRepo | null>(null)
  const [against, setAgainst] = useState<string | null>(null)
  const [note, setNote] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [all, setAll] = useState(false)
  const live = useLiveOn(project)
  const load = useCallback(
    () =>
      commands.designRepoStatus(project).then(setS, (e) => {
        setS(null)
        setNote(String(e))
      }),
    [project],
  )
  useEffect(() => {
    setNote(null)
    setAgainst(null)
    void load()
    window.addEventListener('focus', load)
    return () => window.removeEventListener('focus', load)
  }, [load])
  // Edits settle, then the count follows them.
  const nodes = useDoc((d) => d.nodes)
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs again when the design changes
  useEffect(() => {
    const t = setTimeout(() => void load(), 1500)
    return () => clearTimeout(t)
  }, [nodes, load])
  if (!s)
    return note ? (
      <Block title="Designs in Git" data="designs">
        <p className="t-secondary text-ink-2">{note}</p>
      </Block>
    ) : null
  const options = [
    ...(s.saved ? [{ value: 'saved', label: 'Saved files' }] : []),
    ...s.refs.map((r) => ({ value: r, label: r, hint: r === s.branch ? 'current' : undefined })),
  ]
  const pick = options.some((o) => o.value === against) ? against : (options[0]?.value ?? null)
  const save = async () => {
    setBusy(true)
    try {
      const r = await commands.designRepoSave(project)
      const n = r.written + r.removed
      setNote(n ? `Saved ${n} ${n === 1 ? 'file' : 'files'}. Commit them with your code.` : 'Already up to date.')
    } catch (e) {
      setNote(String(e))
    }
    await load()
    setBusy(false)
  }
  return (
    <Block
      title="Designs in Git"
      data="designs"
      action={
        live ? undefined : (
          <Button size="sm" variant="secondary" disabled={busy || (s.saved && !s.unsaved)} onClick={() => void save()}>
            {busy ? 'Saving…' : 'Save to repo'}
          </Button>
        )
      }
    >
      <div className="space-y-1">
        <p className="t-body font-medium text-ink" data-design-state>
          {live
            ? 'The files follow the canvas'
            : !s.saved
              ? 'Not saved in this repo yet'
              : s.unsaved
                ? `${s.unsaved} ${s.unsaved === 1 ? 'frame differs' : 'frames differ'} from the saved files`
                : 'Saved files match the canvas'}
        </p>
        <p className="truncate font-mono text-[11px] leading-[15px] text-ink-2" title={s.folder}>
          {s.folder}
        </p>
      </div>
      <LiveFiles project={project} onChange={() => void load()} />
      {options.length > 0 && (
        <div className="flex items-center gap-2">
          <div className="min-w-0 flex-1">
            <Choice label="Compare the canvas with" value={pick} options={options} onChange={setAgainst} />
          </div>
          <Button size="sm" variant="secondary" disabled={!pick} onClick={() => useRepoCompare.getState().show(pick)}>
            Compare
          </Button>
        </div>
      )}
      {s.commits.length > 0 && (
        <div className="space-y-1" data-design-history>
          <p className="t-secondary text-ink-3">History</p>
          <ul className="-mx-2">
            {(all ? s.commits : s.commits.slice(0, 4)).map((c) => (
              <li key={c.id}>
                <button
                  type="button"
                  aria-label={`Compare with ${c.subject}`}
                  onClick={() => useRepoCompare.getState().show(c.id, c.subject)}
                  className="flex h-7 w-full items-center gap-2 rounded-control px-2 text-left text-[12px] outline-none transition-colors motion hover:bg-[var(--hover)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]"
                >
                  <span className="min-w-0 flex-1 truncate text-ink">{c.subject}</span>
                  <span className="shrink-0 text-[11px] text-ink-3">{c.when}</span>
                </button>
              </li>
            ))}
          </ul>
          {s.commits.length > 4 && (
            <Button size="sm" variant="ghost" className="-ml-2.5" onClick={() => setAll(!all)}>
              {all ? 'Show fewer' : `Show all ${s.commits.length}`}
            </Button>
          )}
        </div>
      )}
      {note && (
        <p role="status" className="t-secondary text-ink-2">
          {note}
        </p>
      )}
    </Block>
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

  if (!inTauri) {
    return (
      <Block title="Linked repo">
        <p className="t-secondary leading-[18px] text-ink-2">Linking a code repo runs in the desktop app.</p>
      </Block>
    )
  }

  if (!repo) {
    return (
      <Block title="Linked repo">
        <p className="t-secondary leading-[18px] text-ink-2">
          Connect a local repository so agents read its components and tokens, preview the running app, and write
          changes when you allow it.
        </p>
        <Button size="sm" variant="secondary" icon={I.folder} disabled={busy} onClick={() => void link()}>
          Link a repo…
        </Button>
        {note && <p className="t-secondary text-ink-2">{note}</p>}
      </Block>
    )
  }

  const stack = [...repo.frameworks, ...repo.styling].map((s) => s.charAt(0).toUpperCase() + s.slice(1)).join(', ')
  const name = repo.name ?? (repo.link.path ?? '').split(/[\\/]/).pop()
  const parts = (repo.link.path ?? '').split(/[\\/]/).filter(Boolean)
  const where = parts.length > 2 ? `…/${parts.slice(-2).join('/')}` : (repo.link.path ?? '')
  const tokCount = repo.tokens ?? 0
  const compCount = repo.components ?? 0
  const readAgain = () =>
    void run(async () => {
      await commands.repoScan(project, true)
      setRepo(await commands.repoGet(project))
    })

  return (
    <div data-repo className="divide-y divide-[var(--hairline)]">
      <Block
        title="Linked repo"
        action={
          <div className="flex items-center gap-0.5">
            <Tip label="Rescan repository">
              <Button
                size="sm"
                variant="ghost"
                icon={I.retry}
                aria-label="Read again"
                disabled={busy}
                onClick={readAgain}
              />
            </Tip>
            <Tip label="Unlink repository">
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
        <div className="flex items-center gap-3">
          <span
            aria-hidden
            className="grid size-8 shrink-0 place-items-center rounded-[8px] bg-[var(--hover)] text-ink-2"
          >
            <I.branch size={15} />
          </span>
          <div className="min-w-0 flex-1">
            <p className="t-body truncate font-semibold text-ink" title={repo.link.path}>
              {name}
            </p>
            <p className="mt-0.5 truncate font-mono text-[11px] leading-[15px] text-ink-2" title={repo.link.path}>
              {where}
            </p>
          </div>
        </div>

        {/* The stack is the long value: it gets its own line and wraps; the two counts sit below. */}
        <dl className="grid grid-cols-2 gap-x-4 gap-y-2.5 border-y border-[var(--hairline)] py-3">
          <div className="col-span-2">
            <dt className="text-[10.5px] leading-[14px] text-ink-2">Stack</dt>
            <dd className="mt-0.5 text-[12px] leading-[17px] font-medium text-ink">{stack || '—'}</dd>
          </div>
          <div>
            <dt className="text-[10.5px] leading-[14px] text-ink-2">Tokens</dt>
            <dd className="t-num mt-0.5 text-[12px] font-medium text-ink">{tokCount}</dd>
          </div>
          <div>
            <dt className="text-[10.5px] leading-[14px] text-ink-2">Components</dt>
            <dd className="t-num mt-0.5 text-[12px] font-medium text-ink">{compCount}</dd>
          </div>
        </dl>

        {tokCount > 0 && (
          <Button
            size="sm"
            variant="secondary"
            className="w-full justify-center"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                const r = await commands.repoImportTokens(project, null)
                setNote(
                  `Imported ${r.imported.length} ${r.imported.length === 1 ? 'token' : 'tokens'}${r.skipped.length ? `; ${r.skipped.length} skipped` : ''}.`,
                )
              })
            }
          >
            Bring in {tokCount} {tokCount === 1 ? 'token' : 'tokens'}
          </Button>
        )}
        {note && <p className="t-secondary text-ink-2">{note}</p>}
      </Block>

      <DesignFiles project={project} />

      <DevServer
        project={project}
        link={repo.link}
        onUpdate={(patch) => void update(patch)}
        onUrl={() => void commands.repoGet(project).then(setRepo)}
      />

      <Block title="Code changes" data="code">
        <SwitchRow
          label="Let agents change code"
          hint="Every change can be undone. Never .git."
          checked={!!repo.link.allowWrite}
          onChange={(v) => void update({ allowWrite: v })}
        />
        <CodeChanges project={project} />
      </Block>
    </div>
  )
}
