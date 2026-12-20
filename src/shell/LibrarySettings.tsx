// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Settings → Library (D-200): what agents installed from what the user pasted (skills, fonts,
 * icon sets, kits, styles, references), the paste box that hands a paste to the dock's agent,
 * and whether installs ask first.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { DesignSkill, LibraryItem_Serialize as Item, LibraryKind } from '../bindings'
import { loadInEditor, useLibraryFonts } from '../canvas/fonts'
import { backend } from '../doc/backend'
import { useDoc } from '../doc/store'
import { inTauri, useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I, type IconType } from '../ui/icons'
import { Button, cx, IconButton, SwitchRow } from '../ui/kit'
import { useAgents } from './agents'
import { Section } from './SettingsDialog'

const KINDS: { kind: LibraryKind; label: string; icon: IconType; empty: string }[] = [
  { kind: 'skill', label: 'Skills', icon: I.skill, empty: 'skills' },
  { kind: 'font', label: 'Fonts', icon: I.typeface, empty: 'fonts' },
  { kind: 'icons', label: 'Icon sets', icon: I.shapes, empty: 'icon sets' },
  { kind: 'kit', label: 'Kits', icon: I.component, empty: 'kits' },
  { kind: 'style', label: 'Styles', icon: I.paint, empty: 'styles' },
  { kind: 'reference', label: 'References', icon: I.note, empty: 'references' },
]

/** The prompt the paste box hands to the agent. */
export const installPrompt = (paste: string) =>
  `Install these into my Beryl library (canvas_guide("library") has the procedure):\n\n${paste.trim()}`

const host = (source: string) => {
  if (!/^https?:\/\//.test(source)) return source
  try {
    const u = new URL(source)
    return `${u.host.replace(/^www\./, '')}${u.pathname.replace(/\/tree\/[^/]+/, '').replace(/\/$/, '')}`
  } catch {
    return source
  }
}

const day = (ms: number | null) =>
  ms ? new Date(ms).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' }) : ''

const updatable = (it: Item) => it.kind !== 'kit' && /^https:\/\//.test(it.source)

export function LibrarySettings() {
  const [items, setItems] = useState<Item[] | null>(null)
  const refresh = useCallback(() => {
    void backend.library().then(setItems, () => setItems([]))
  }, [])
  useEffect(() => {
    refresh()
    if (!inTauri) return
    const off = listen('library-changed', refresh)
    return () => void off.then((f) => f())
  }, [refresh])

  const { settings, update } = useSettings()
  const total = items?.length ?? 0
  const present = KINDS.filter((k) => items?.some((i) => i.kind === k.kind))
  const missing = KINDS.filter((k) => !items?.some((i) => i.kind === k.kind))

  return (
    <div className="flex flex-col">
      <p className="mb-4 max-w-[52ch] px-1 text-[12px] leading-[18px] text-ink-3">
        Skills, fonts, icon sets and kits your agents installed from what you pasted. Every project and every agent can
        use them.
      </p>
      <PasteBox />
      <CoreSkills />
      <Section title="Adding">
        <div className="px-3.5 py-1.5">
          <SwitchRow
            label="Let agents add without asking"
            hint="Skills, fonts, pictures, design files and web pages come in at once. Replacing or removing something still asks."
            checked={settings.libraryWithoutAsking}
            onChange={(v) => update((s) => ({ ...s, libraryWithoutAsking: v }))}
          />
        </div>
      </Section>
      {items !== null && total === 0 && (
        <Section title="Your library">
          <div className="flex items-center gap-3 px-3.5 py-4">
            <span className="lib-empty grid size-9 shrink-0 place-items-center rounded-[10px] text-ink-3">
              <I.library size={18} />
            </span>
            <p className="text-[12px] leading-[18px] text-ink-3">
              Nothing yet. Paste a skill, a font repo, an icon set or a post full of links above, and your agent
              installs what is worth keeping.
            </p>
          </div>
        </Section>
      )}
      {present.map((k) => (
        <Section key={k.kind} title={`${k.label} · ${items?.filter((i) => i.kind === k.kind).length}`}>
          {items
            ?.filter((i) => i.kind === k.kind)
            .map((it) => (
              <ItemRow key={it.id} item={it} icon={k.icon} onChanged={refresh} />
            ))}
        </Section>
      ))}
      {total > 0 && missing.length > 0 && (
        <p className="mt-3 px-1 text-[11.5px] leading-4 text-ink-3">No {missing.map((m) => m.empty).join(', ')} yet.</p>
      )}
    </div>
  )
}

/** The skills every agent reads before its first design (D-214): the user's to change as better
 *  ones come along, bundled or from the library. */
function CoreSkills() {
  const { settings, update } = useSettings()
  const [all, setAll] = useState<DesignSkill[]>([])
  useEffect(() => {
    void backend.designSkills().then(setAll, () => setAll([]))
  }, [])
  const core = settings.coreSkills
  const name = (topic: string) => all.find((s) => s.topic === topic)?.name ?? topic
  const set = (list: string[]) => update((s) => ({ ...s, coreSkills: list }))
  const addable = all.filter((s) => !core.includes(s.topic))
  const add = (
    <Menu.Root>
      <Menu.Trigger asChild>
        <IconButton icon={I.plus} label="Add a core skill" className="size-6" disabled={addable.length === 0} />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content
          align="end"
          sideOffset={6}
          className="pop glass-pop z-50 max-h-[320px] w-max min-w-56 overflow-y-auto p-1.5"
        >
          {addable.map((s) => (
            <Menu.Item key={s.topic} className="menu-row" onSelect={() => set([...core, s.topic])}>
              <I.skill size={14} className="text-ink-3" />
              <span className="flex-1">{s.name}</span>
            </Menu.Item>
          ))}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
  return (
    <Section title="Core skills" action={add}>
      {core.length === 0 && <div className="px-3.5 py-2.5 text-[12.5px] text-ink-3">None</div>}
      {core.map((topic) => (
        <div key={topic} className="flex items-center gap-2.5 px-3.5 py-1.5">
          <span aria-hidden className="lib-glyph grid size-7 shrink-0 place-items-center rounded-[8px] text-ink-2">
            <I.skill size={14} />
          </span>
          <span className="flex-1 truncate text-[12.5px] leading-[18px] font-medium text-ink">{name(topic)}</span>
          <IconButton
            icon={I.close}
            label={`Remove ${name(topic)}`}
            className="size-6"
            onClick={() => set(core.filter((t) => t !== topic))}
          />
        </div>
      ))}
    </Section>
  )
}

/** The paste box: hands the paste to the dock's agent, or copies the request for another agent. */
function PasteBox() {
  const [text, setText] = useState('')
  const [copied, setCopied] = useState(false)
  const area = useRef<HTMLTextAreaElement>(null)
  const inProject = useDoc((s) => !!s.project)
  const agents = useAgents((s) => s.list)
  const hasAgent = !!agents?.some((a) => a.path)
  const ready = text.trim().length > 0
  useEffect(() => {
    if (useAgents.getState().list === null) void useAgents.getState().load()
  }, [])

  // Four rows, growing to ten.
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measured as the text changes
  useLayoutEffect(() => {
    const el = area.current
    if (!el) return
    el.style.height = 'auto'
    const line = 18
    el.style.height = `${Math.min(Math.max(el.scrollHeight, line * 4 + 16), line * 10 + 16)}px`
  }, [text])

  const send = () => {
    if (!ready) return
    const { setSettingsOpen, sendToDock } = useUi.getState()
    sendToDock(installPrompt(text))
    useSettings.getState().update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, open: true } } }))
    setSettingsOpen(false)
    setText('')
  }
  const copy = async () => {
    if (!ready) return
    await navigator.clipboard.writeText(installPrompt(text)).catch(() => {})
    setCopied(true)
    setTimeout(() => setCopied(false), 1600)
  }

  const blocked = !inProject ? 'Open a project first' : !hasAgent ? 'Connect an agent first' : null
  return (
    <div>
      <div className="lib-paste settings-card overflow-hidden">
        <textarea
          ref={area}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) send()
          }}
          aria-label="Paste to install"
          placeholder={
            'Paste skills, a GitHub repo, a font, an icon set or a post full of links…\ngithub.com/ibelick/skills\nhttps://bklit.com'
          }
          className="block w-full resize-none bg-transparent px-3.5 pt-3 pb-2 font-mono text-[12px] leading-[18px] text-ink outline-none placeholder:text-ink-3"
        />
        <div className="flex items-center gap-2 px-2.5 pt-1 pb-2.5">
          <span className="min-w-0 flex-1 truncate px-1 text-[11.5px] leading-4 text-ink-3">
            {blocked ?? (ready ? 'Ctrl Enter sends' : '')}
          </span>
          <Button
            size="sm"
            variant="ghost"
            icon={copied ? I.check : I.copy}
            disabled={!ready}
            onClick={() => void copy()}
          >
            {copied ? 'Copied' : 'Copy for any agent'}
          </Button>
          <Button size="sm" variant="ink" icon={I.send} disabled={!ready || !!blocked} onClick={send}>
            Install with agent
          </Button>
        </div>
      </div>
      <p className="mt-2 px-1 text-[11.5px] leading-4 text-ink-3">
        Your agent reads it, checks each licence, and installs only what is worth keeping. A post or a list of links
        works as it is.
      </p>
    </div>
  )
}

function ItemRow({ item, icon: Icon, onChanged }: { item: Item; icon: IconType; onChanged: () => void }) {
  const [confirm, setConfirm] = useState(false)
  const [busy, setBusy] = useState<'update' | 'remove' | null>(null)
  const [error, setError] = useState<string | null>(null)
  const fontLoaded = useLibraryFonts((s) => s.fonts.some((f) => f.family === item.name))
  // The row shows a font in its own face: load it into the editor once the library lists it.
  useEffect(() => {
    if (item.kind === 'font' && fontLoaded) void loadInEditor(item.name)
  }, [item.kind, item.name, fontLoaded])

  const run = async (what: 'update' | 'remove') => {
    setBusy(what)
    setError(null)
    try {
      if (what === 'remove') await backend.removeLibraryItem(item.id)
      else await backend.updateLibraryItem(item.id)
      onChanged()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(null)
      setConfirm(false)
    }
  }

  return (
    // As compact as the other settings rows: name, licence and source on one line, the summary on one.
    <div className="lib-row px-3.5 py-2" data-kind={item.kind}>
      <div className="flex items-center gap-2.5">
        <span aria-hidden className="lib-glyph grid size-7 shrink-0 place-items-center rounded-[8px] text-ink-2">
          <Icon size={14} />
        </span>
        <div className="min-w-0 flex-1">
          <div className="flex min-w-0 items-baseline gap-2">
            <span
              className="max-w-[60%] shrink-0 truncate text-[12.5px] leading-[18px] font-medium text-ink"
              style={item.kind === 'font' && fontLoaded ? { fontFamily: `"${item.name}"` } : undefined}
            >
              {item.name}
            </span>
            <span className="lib-licence shrink-0 rounded-[5px] px-1.5 font-mono text-[10.5px] leading-4 text-ink-3">
              {item.license || 'licence unknown'}
            </span>
            <span
              className="min-w-0 truncate text-[11px] leading-4 text-ink-3"
              title={`${item.source}${item.installed ? ` · ${day(item.updated ?? item.installed)}` : ''}`}
            >
              {host(item.source)}
            </span>
          </div>
          {item.summary && <p className="truncate text-[11.5px] leading-4 text-ink-3">{item.summary}</p>}
          {error && <p className="mt-1 text-[11.5px] leading-4 text-danger">{error}</p>}
        </div>
        {confirm ? (
          <div className="flex shrink-0 items-center gap-1">
            <span className="mr-1 text-[11.5px] text-ink-2">
              {item.kind === 'font' ? 'Remove? Projects keep fonts they use' : 'Remove?'}
            </span>
            <Button size="sm" variant="ghost" onClick={() => setConfirm(false)}>
              Cancel
            </Button>
            <Button size="sm" variant="secondary" disabled={busy !== null} onClick={() => void run('remove')}>
              Remove
            </Button>
          </div>
        ) : (
          <div className={cx('lib-actions flex shrink-0 items-center gap-0.5', busy && 'opacity-100')}>
            {updatable(item) && (
              <IconButton
                icon={busy === 'update' ? I.spinner : I.retry}
                label={`Update ${item.name}`}
                iconSize={14}
                className={cx('size-7', busy === 'update' && 'animate-spin')}
                disabled={busy !== null}
                onClick={() => void run('update')}
              />
            )}
            <IconButton
              icon={I.trash}
              label={`Remove ${item.name}`}
              iconSize={14}
              className="size-7"
              disabled={busy !== null}
              onClick={() => setConfirm(true)}
            />
          </div>
        )}
      </div>
    </div>
  )
}
