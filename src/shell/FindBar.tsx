// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Find and replace (D-262), Ctrl+F. A small island at the top of the canvas: what to look for,
 * where, and the places it was found. A place is a button that goes there; with something in
 * Replace, the row shows what it becomes. Nothing is changed until Replace is pressed.
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import { type Query as AnyQuery, commands, type Found, type Hit, type Place } from '../bindings'

type Query = Required<AnyQuery>

import { reveal } from '../canvas/reveal'
import { useDoc } from '../doc/store'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Tip } from '../ui/kit'

export const useFind = create<{ open: boolean; bump: number }>(() => ({ open: false, bump: 0 }))
/** Opens the bar, or puts the cursor back in it. */
export const openFind = () => useFind.setState((s) => ({ open: true, bump: s.bump + 1 }))

const PLACES: { id: Place; label: string }[] = [
  { id: 'text', label: 'Text' },
  { id: 'layer', label: 'Layers' },
  { id: 'frame', label: 'Frames' },
  { id: 'page', label: 'Pages' },
]
const same = (h: Hit, o: Hit | null) => !!o && h.id === o.id && h.place === o.place && h.attr === o.attr

export function FindBar() {
  const open = useFind((s) => s.open)
  const project = useDoc((s) => s.project?.id ?? null)
  if (!open || !project) return null
  return <Bar key={project} project={project} />
}

function Toggle({
  on,
  label,
  onClick,
  children,
}: {
  on: boolean
  label: string
  onClick: () => void
  children: string
}) {
  return (
    <Tip label={label}>
      <button
        type="button"
        aria-pressed={on}
        aria-label={label}
        onClick={onClick}
        className={cx(
          'h-6 shrink-0 rounded-[6px] px-1.5 text-[11.5px] outline-none transition-colors motion focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]',
          on ? 'bg-accent-subtle text-accent' : 'text-ink-2 hover:bg-[var(--hover)] hover:text-ink',
        )}
      >
        {children}
      </button>
    </Tip>
  )
}

/** The words around the first match, with the match marked. */
function Line({ hit, query }: { hit: Hit; query: Query }) {
  const at = query.regex
    ? -1
    : query.case
      ? hit.text.indexOf(query.text)
      : hit.text.toLowerCase().indexOf(query.text.toLowerCase())
  if (hit.after != null && hit.after !== hit.text)
    return (
      <span className="min-w-0 flex-1 truncate">
        <span className="text-ink-3 line-through">{hit.text}</span> <span className="text-ink">{hit.after}</span>
      </span>
    )
  if (at < 0) return <span className="min-w-0 flex-1 truncate text-ink">{hit.text}</span>
  const from = at > 24 ? at - 18 : 0
  return (
    <span className="min-w-0 flex-1 truncate text-ink-2">
      {from > 0 && '…'}
      {hit.text.slice(from, at)}
      <span className="font-medium text-ink">{hit.text.slice(at, at + query.text.length)}</span>
      {hit.text.slice(at + query.text.length)}
    </span>
  )
}

function Bar({ project }: { project: string }) {
  const bump = useFind((s) => s.bump)
  const pageId = useDoc((s) => s.pageId)
  const nodes = useDoc((s) => s.nodes)
  const [text, setText] = useState('')
  const [with_, setWith] = useState('')
  const [replacing, setReplacing] = useState(false)
  const [opts, setOpts] = useState({ case: false, word: false, all: false })
  const [places, setPlaces] = useState<Place[]>([])
  const [found, setFound] = useState<Found | null>(null)
  const [at, setAt] = useState<Hit | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLUListElement>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: Ctrl+F again comes back to the field
  useEffect(() => {
    input.current?.focus()
    input.current?.select()
  }, [bump])

  const query: Query = {
    text,
    places,
    case: opts.case,
    word: opts.word,
    regex: false,
    page: opts.all ? null : pageId,
    ids: [],
  }
  const key = JSON.stringify([query, replacing && with_, replacing])
  const latest = useRef(query)
  latest.current = query
  const look = useCallback(async () => {
    const q = latest.current
    if (!q.text) {
      setFound(null)
      return
    }
    try {
      const f = await commands.findText(project, q, replacing ? with_ : null)
      if (latest.current.text === q.text) {
        setFound(f)
        setError(null)
      }
    } catch (e) {
      setError(String(e))
    }
  }, [project, replacing, with_])
  // Typing settles, and an edit on the canvas looks again.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` stands for the query, `nodes` for the page
  useEffect(() => {
    const t = setTimeout(() => void look(), 140)
    return () => clearTimeout(t)
  }, [key, nodes, look])

  const hits = found?.hits ?? []
  const index = hits.findIndex((h) => same(h, at))
  const go = (h: Hit | undefined) => {
    if (!h) return
    setAt(h)
    if (h.frame) void reveal(h.page, h.frame, h.id)
    else void useDoc.getState().switchPage(h.page)
  }
  const step = (d: number) => {
    if (!hits.length) return
    const next = index < 0 ? (d > 0 ? 0 : hits.length - 1) : (index + d + hits.length) % hits.length
    go(hits[next])
    list.current?.children[next]?.scrollIntoView({ block: 'nearest' })
  }
  const close = () => useFind.setState({ open: false })
  const replace = async (one: boolean) => {
    const h = one ? (hits[index] ?? hits[0]) : null
    setBusy(true)
    try {
      const r = await commands.replaceText(
        project,
        query,
        with_,
        h ? [{ place: h.place, id: h.id, attr: h.attr }] : null,
      )
      if (!one) {
        const locked = r.locked ? `, ${r.locked} locked left alone` : ''
        useDoc.getState().say(`Replaced ${r.total}${locked}`)
      }
      if (h) go(hits[hits.indexOf(h) + 1])
      await useDoc.getState().refreshPages()
      await look()
      // The button goes quiet when nothing is left; the field keeps the keyboard.
      if (!one) input.current?.focus()
    } catch (e) {
      setError(String(e))
    }
    setBusy(false)
  }
  const field =
    'h-8 min-w-0 flex-1 bg-transparent text-[12.5px] text-ink outline-none placeholder:text-ink-3 [&::-webkit-search-cancel-button]:hidden'
  return (
    <search
      aria-label="Find and replace"
      data-find-bar
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault()
          e.stopPropagation()
          close()
        }
      }}
      className="island pointer-events-auto mx-auto flex w-[440px] max-w-full flex-col overflow-hidden"
    >
      <div className="flex h-10 items-center gap-1 pr-1 pl-3">
        <I.search size={14} className="mr-1.5 shrink-0 text-ink-3" />
        <input
          ref={input}
          type="search"
          aria-label="Find"
          placeholder="Find"
          value={text}
          spellCheck={false}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault()
              step(e.key === 'ArrowUp' || e.shiftKey ? -1 : 1)
            }
          }}
          className={field}
        />
        {text && found && (
          <span role="status" className="shrink-0 px-1 text-[11.5px] tabular-nums text-ink-3">
            {index >= 0 ? `${index + 1} of ${hits.length}` : found.total}
          </span>
        )}
        <Toggle on={opts.case} label="Match case" onClick={() => setOpts((o) => ({ ...o, case: !o.case }))}>
          Aa
        </Toggle>
        <Toggle on={opts.word} label="Whole words" onClick={() => setOpts((o) => ({ ...o, word: !o.word }))}>
          Word
        </Toggle>
        <Toggle on={replacing} label="Show replace" onClick={() => setReplacing((r) => !r)}>
          Replace
        </Toggle>
        <IconButton icon={I.close} label="Close" keys="Esc" iconSize={12} className="size-7" onClick={close} />
      </div>
      {replacing && (
        <div className="flex h-10 items-center gap-1 pr-1.5 pl-[34px] shadow-[inset_0_1px_0_var(--hairline)]">
          <input
            aria-label="Replace with"
            placeholder="Replace with"
            value={with_}
            spellCheck={false}
            onChange={(e) => setWith(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && hits.length && !busy) void replace(!(e.ctrlKey || e.metaKey))
            }}
            className={field}
          />
          <Button size="sm" variant="ghost" disabled={busy || !hits.length} onClick={() => void replace(true)}>
            Replace
          </Button>
          <Button size="sm" variant="secondary" disabled={busy || !hits.length} onClick={() => void replace(false)}>
            All{found?.total ? ` ${found.total}` : ''}
          </Button>
        </div>
      )}
      {text && (
        <>
          <div className="flex items-center gap-0.5 px-2 pb-1.5">
            {PLACES.map((p) => (
              <Toggle
                key={p.id}
                on={places.includes(p.id)}
                label={`Look in ${p.label.toLowerCase()} only`}
                onClick={() => setPlaces((l) => (l.includes(p.id) ? l.filter((x) => x !== p.id) : [...l, p.id]))}
              >
                {p.label}
              </Toggle>
            ))}
            <span className="flex-1" />
            <Toggle on={opts.all} label="Look on every page" onClick={() => setOpts((o) => ({ ...o, all: !o.all }))}>
              All pages
            </Toggle>
          </div>
          {hits.length > 0 ? (
            <ul
              ref={list}
              className="max-h-[232px] overflow-y-auto overscroll-contain px-1.5 pb-1.5 [scrollbar-width:none]"
            >
              {hits.map((h) => (
                <li key={`${h.place}-${h.id}-${h.attr ?? ''}`}>
                  <button
                    type="button"
                    onClick={() => go(h)}
                    aria-current={same(h, at) || undefined}
                    className={cx(
                      'flex h-7 w-full items-center gap-3 rounded-[7px] px-2 text-left text-[12px] outline-none focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]',
                      same(h, at) ? 'bg-accent-subtle' : 'hover:bg-[var(--hover)]',
                    )}
                  >
                    <Line hit={h} query={query} />
                    <span className="max-w-[45%] shrink-0 truncate text-[11.5px] text-ink-3">
                      {h.place === 'page'
                        ? 'Page name'
                        : h.place === 'frame'
                          ? 'Frame name'
                          : `${h.place === 'layer' ? 'Layer in ' : ''}${opts.all ? `${h.pageName}, ` : ''}${h.frameName}`}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            found && (
              <p className="px-3 pb-3 text-[12px] text-ink-2">
                Nothing found{opts.all ? '' : ' on this page'}.
                {!opts.all && (
                  <button
                    type="button"
                    onClick={() => setOpts((o) => ({ ...o, all: true }))}
                    className="ml-1 text-ink underline underline-offset-2 outline-none focus-visible:shadow-[0_0_0_1px_var(--selection)]"
                  >
                    Look on every page
                  </button>
                )}
              </p>
            )
          )}
        </>
      )}
      {error && (
        <p role="alert" className="px-3 pb-3 text-[12px] text-danger">
          {error}
        </p>
      )}
    </search>
  )
}
