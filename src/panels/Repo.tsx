// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The linked repo (D-167), in the Code tab: link a folder, see what Beryl read from it (frameworks,
 * styling, tokens, components), bring its tokens in, and decide what Beryl may do with it (run
 * its dev server, let agent turns change files). Agents do the rest through the repo tools.
 */

import { useEffect, useState } from 'react'
import { commands, type RepoSummary } from '../bindings'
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
      const saved = await commands.repoUpdate(
        project,
        l.devCommand ?? null,
        l.devUrl ?? null,
        !!l.allowDev,
        !!l.allowWrite,
      )
      setRepo({ ...repo, link: saved })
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
        {note && <p className="t-secondary text-ink-2">{note}</p>}
      </div>
    </Section>
  )
}
