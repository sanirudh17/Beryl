// SPDX-License-Identifier: AGPL-3.0-only
/**
 * A project's modes (D-246): light and dark, and any it adds ("High contrast", "Brand B",
 * "Compact"). A token can hold a value per mode; a frame shows one. A row here puts every frame on
 * the page in that mode, so a page is checked in each with one click.
 */

import { useState } from 'react'
import { changeDesign, designApi, type Mode } from '../design/system'
import { useDoc } from '../doc/store'
import type { NodeData } from '../doc/types'
import { I } from '../ui/icons'
import { cx, IconButton } from '../ui/kit'
import { Section } from './fields'

const themeOf = (n: NodeData) => n.link?.find(([k]) => k === 'theme')?.[1] ?? 'light'

/** Puts every frame on the open page in one mode. */
async function showPageIn(mode: string) {
  const { nodes, ops, say } = useDoc.getState()
  const frames = [...nodes.values()].filter((n) => n.kind === 'frame' && !n.parent && themeOf(n) !== mode)
  try {
    for (const f of frames)
      await ops(f.id, [{ op: 'set_link', ids: [f.id], link: { theme: mode === 'light' ? null : mode } }])
  } catch (e) {
    say(String(e instanceof Error ? e.message : e))
  }
}

export function ModesSection({ project, modes }: { project: string; modes: Mode[] }) {
  const nodes = useDoc((s) => s.nodes)
  const [editing, setEditing] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const frames = [...nodes.values()].filter((n) => n.kind === 'frame' && !n.parent)
  const shown = new Set(frames.map(themeOf))
  // Mixed pages mark no row: each frame keeps its own mode until one is chosen for all.
  const now = shown.size === 1 ? [...shown][0] : null
  const rows = [
    { id: 'light', name: 'Light', own: false },
    { id: 'dark', name: 'Dark', own: false },
    ...modes.map((m) => ({ id: m.id, name: m.name, own: true })),
  ]
  const save = async (id: string | null, name: string) => {
    setEditing(null)
    const was = modes.find((m) => m.id === id)?.name
    if (!name.trim() || name.trim() === was) return
    try {
      setError(null)
      await changeDesign(project, () => designApi.putMode(project, id, name))
    } catch (e) {
      setError(String(e instanceof Error ? e.message : e))
    }
  }
  const input = (id: string | null, name: string) => (
    <input
      key={id ?? 'new'}
      // biome-ignore lint/a11y/noAutofocus: it opens from the user's click on add or rename
      autoFocus
      defaultValue={name}
      placeholder="High contrast"
      aria-label="Mode name"
      className="h-7 w-full rounded-control bg-surface px-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--selection)] outline-none placeholder:text-ink-3"
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur()
        if (e.key === 'Escape') {
          e.currentTarget.value = name
          setEditing(null)
        }
      }}
      onBlur={(e) => void save(id, e.currentTarget.value)}
    />
  )
  return (
    <Section
      title="Modes"
      count={rows.length}
      collapsible={modes.length === 0}
      action={
        <IconButton
          icon={I.plus}
          label="Add a mode"
          iconSize={14}
          className="-my-1 size-6!"
          onClick={() => setEditing('')}
        />
      }
      startOpen={editing === ''}
    >
      <div className="-mx-2 flex flex-col" data-modes>
        {rows.map((m) =>
          editing === m.id && m.own ? (
            input(m.id, m.name)
          ) : (
            <div key={m.id} className="group relative">
              <button
                type="button"
                data-mode={m.id}
                aria-pressed={now === m.id}
                title={`Show this page in ${m.name}`}
                onClick={() => void showPageIn(m.id)}
                onDoubleClick={() => m.own && setEditing(m.id)}
                className={cx(
                  'flex h-7 w-full min-w-0 items-center gap-2 rounded-control px-2 text-left text-[12px] outline-none hover:bg-[var(--hover)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]',
                  now === m.id ? 'text-ink' : 'text-ink-2',
                )}
              >
                <span className="min-w-0 truncate">{m.name}</span>
                {now === m.id && (
                  <span
                    className={cx(
                      'ml-auto text-[11px] text-ink-3',
                      m.own && 'group-focus-within:opacity-0 group-hover:opacity-0',
                    )}
                  >
                    This page
                  </span>
                )}
              </button>
              {m.own && (
                <span className="absolute top-0.5 right-1 flex opacity-0 group-focus-within:opacity-100 group-hover:opacity-100">
                  <IconButton
                    icon={I.rename}
                    iconSize={12}
                    label={`Rename ${m.name}`}
                    className="size-6!"
                    onClick={() => setEditing(m.id)}
                  />
                  <IconButton
                    icon={I.close}
                    iconSize={12}
                    label={`Remove ${m.name}`}
                    className="size-6!"
                    onClick={() => void changeDesign(project, () => designApi.removeMode(project, m.id))}
                  />
                </span>
              )}
            </div>
          ),
        )}
        {editing === '' && input(null, '')}
      </div>
      {error && (
        <p role="alert" className="text-[11.5px] text-danger">
          {error}
        </p>
      )}
    </Section>
  )
}
