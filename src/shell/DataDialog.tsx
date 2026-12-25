// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Fill with data (D-266): the selected card or row, repeated for every row of a file, a sheet's
 * link or an API's answer. Layers named like fields are matched; the rest are picked by hand.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { useEffect, useState } from 'react'
import { create } from 'zustand'
import { commands, type Table } from '../bindings'
import { useDoc } from '../doc/store'
import { layerName, type NodeData, runsText } from '../doc/types'
import { Choice } from '../panels/fields'
import { I } from '../ui/icons'
import { Button } from '../ui/kit'

const useData = create<{ id: string | null }>(() => ({ id: null }))
export const openData = (id: string | undefined) => useData.setState({ id: id ?? null })

const NONE = ''
const plain = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')
const linked = (n: NodeData | undefined, key: string) => n?.link?.find(([k]) => k === key)?.[1]

/** The texts and pictures inside a layer, in order. */
function leaves(id: string): NodeData[] {
  const { nodes, children } = useDoc.getState()
  const out: NodeData[] = []
  const walk = (k: string) => {
    const n = nodes.get(k)
    if (!n) return
    if (n.tag === 'img' || runsText(n.text).trim()) out.push(n)
    for (const c of children.get(k) ?? []) walk(c)
  }
  walk(id)
  return out
}

/** What a layer shows already, or the field it is named after. */
function guess(n: NodeData, fields: string[]): string {
  const cell = linked(n, 'cell')
  if (cell) return cell
  const text = runsText(n.text).trim()
  if (/\{\{.+\}\}/.test(text)) return text
  const f = fields.find((x) => plain(x) && (plain(x) === plain(n.name ?? '') || plain(x) === plain(text)))
  return f ? `{{${f}}}` : NONE
}

export function DataDialog() {
  const id = useData((s) => s.id)
  return (
    <Dialog.Root open={!!id} onOpenChange={(o) => !o && openData(undefined)}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/20" />
        <Dialog.Content className="fixed top-1/2 left-1/2 z-[71] flex max-h-[80vh] w-[520px] max-w-[calc(100vw-32px)] -translate-x-1/2 -translate-y-1/2 flex-col rounded-[14px] bg-surface p-5 text-ink shadow-[0_0_0_1px_var(--hairline),0_24px_64px_rgb(0_0_0/0.22)]">
          <Dialog.Title className="text-[15px] font-semibold">Fill with data</Dialog.Title>
          <Dialog.Description className="mt-1 text-[12.5px] leading-[18px] text-ink-3">
            The selected layer is repeated for every row. Fill it again later to bring in changes.
          </Dialog.Description>
          {id && <Form key={id} id={id} />}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function Form({ id }: { id: string }) {
  const [from, setFrom] = useState('')
  const [at, setAt] = useState('')
  const [table, setTable] = useState<Table | null>(null)
  const [map, setMap] = useState<Record<string, string>>({})
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const { project, pageId } = useDoc.getState()
  const layers = leaves(id)

  const read = async (src: string, where: string) => {
    if (!src.trim()) return
    setBusy(true)
    setError(null)
    try {
      const t = await commands.dataRead({ from: src.trim(), at: where.trim() || null })
      setTable(t)
      setMap(Object.fromEntries(leaves(id).map((n) => [n.id, guess(n, t.fields)])))
    } catch (e) {
      setTable(null)
      setError(String(e))
    }
    setBusy(false)
  }
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, for the layer it opened on
  useEffect(() => {
    if (!project || !pageId) return
    void commands
      .dataSource(project.id, pageId, id)
      .then((s) => {
        if (!s) return
        setFrom(s.from)
        setAt(s.at ?? '')
        void read(s.from, s.at ?? '')
      })
      .catch(() => {})
  }, [])

  const chosen = Object.entries(map).filter(([, v]) => v)
  const fill = async () => {
    if (!project || !pageId || !table) return
    setBusy(true)
    setError(null)
    try {
      const r = await commands.dataFill(
        project.id,
        pageId,
        id,
        { from: from.trim(), at: at.trim() || null },
        chosen as [string, string][],
      )
      const lost = r.missing.length
      useDoc
        .getState()
        .say(
          `Filled ${r.ids.length} rows${lost ? `. ${lost} pictures could not be fetched` : ''}`,
          lost ? 'error' : 'info',
        )
      openData(undefined)
    } catch (e) {
      setError(String(e))
      setBusy(false)
    }
  }
  const input =
    'h-[30px] min-w-0 rounded-control bg-surface-2 px-2.5 text-[12.5px] shadow-[inset_0_0_0_1px_var(--hairline)] outline-none placeholder:text-ink-3 focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]'
  return (
    <>
      <div className="mt-4 flex gap-2">
        <input
          aria-label="File or link"
          placeholder="Link to a sheet, CSV or JSON"
          value={from}
          spellCheck={false}
          onChange={(e) => setFrom(e.target.value)}
          onBlur={() => from.trim() && !table && void read(from, at)}
          onKeyDown={(e) => e.key === 'Enter' && void read(from, at)}
          className={`${input} flex-1`}
        />
        <Button
          size="sm"
          variant="secondary"
          onClick={() =>
            void commands.dataPickFile().then((p) => {
              if (!p) return
              setFrom(p)
              setAt('')
              void read(p, '')
            })
          }
        >
          <I.folder size={14} />
          Choose file
        </Button>
      </div>
      <input
        aria-label="Sheet name or place in the JSON"
        placeholder="Sheet name, or where the list is (data.items). Optional"
        value={at}
        spellCheck={false}
        onChange={(e) => setAt(e.target.value)}
        onKeyDown={(e) => e.key === 'Enter' && void read(from, at)}
        className={`${input} mt-2`}
      />
      {error && (
        <p role="alert" className="mt-3 text-[12px] leading-[17px] text-danger">
          {error}
        </p>
      )}
      {table && (
        <>
          <p className="mt-4 text-[12px] text-ink-2">
            {table.total} {table.total === 1 ? 'row' : 'rows'}
            {table.total > table.rows.length ? `, the first ${table.rows.length} are used` : ''}. Pick what each layer
            shows.
          </p>
          <ul
            aria-label="Layers"
            className="mt-2 -mx-1 min-h-0 flex-1 overflow-y-auto overscroll-contain px-1 [scrollbar-width:none]"
          >
            {layers.map((n) => {
              const v = map[n.id] ?? NONE
              const own = v && !table.fields.some((f) => `{{${f}}}` === v)
              const first = v
                ? v.replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (_, f: string) => table.rows[0]?.[f] ?? '')
                : n.tag === 'img'
                  ? 'Picture'
                  : runsText(n.text)
              return (
                <li key={n.id} className="grid grid-cols-[1fr_190px] items-center gap-3 py-1">
                  <span className="min-w-0">
                    <span className="block truncate text-[12.5px]">{layerName(n)}</span>
                    <span className="block truncate text-[11.5px] text-ink-3">{first}</span>
                  </span>
                  <Choice
                    label={`${layerName(n)} shows`}
                    value={v}
                    placeholder="Stays the same"
                    options={[
                      { value: NONE, label: 'Stays the same' },
                      ...(own ? [{ value: v, label: v }] : []),
                      ...table.fields.map((f) => ({ value: `{{${f}}}`, label: f })),
                    ]}
                    onChange={(x) => setMap((m) => ({ ...m, [n.id]: x }))}
                  />
                </li>
              )
            })}
          </ul>
        </>
      )}
      <div className="mt-4 flex justify-end gap-2">
        <Dialog.Close asChild>
          <Button size="sm" variant="ghost">
            Cancel
          </Button>
        </Dialog.Close>
        <Button size="sm" variant="accent" disabled={busy || !table || !chosen.length} onClick={() => void fill()}>
          {busy ? 'Reading…' : table ? `Fill ${table.rows.length} ${table.rows.length === 1 ? 'row' : 'rows'}` : 'Fill'}
        </Button>
      </div>
    </>
  )
}
