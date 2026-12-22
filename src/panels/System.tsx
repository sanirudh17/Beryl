// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The design system in the inspector (BUILD §11 System, step 10; D-156). With nothing selected:
 * the project's tokens (light and dark values), text styles, screens and theme copy and paste.
 * With a frame selected: the screen it is made for and its theme. With text selected: its style.
 */

import * as Popover from '@radix-ui/react-popover'
import { Fragment, useEffect, useState } from 'react'
import type { Token_Deserialize, TokenKind } from '../bindings'
import { componentsApi, type Library, type LibraryUpdate } from '../design/components'
import { changeMemory, memoryApi, useProjectMemory } from '../design/memory'
import { changeDesign, designApi, type Mode, type Screen, type Token, useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import type { NodeData } from '../doc/types'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Segmented, SwitchRow } from '../ui/kit'
import { Choice, Prop, Section } from './fields'
import { ModesSection } from './Modes'
import { TastesSection } from './Tastes'

const KINDS: { value: TokenKind; label: string }[] = [
  { value: 'color', label: 'Colour' },
  { value: 'dimension', label: 'Dimension' },
  { value: 'number', label: 'Number' },
  { value: 'font', label: 'Font family' },
  { value: 'shadow', label: 'Shadow' },
  { value: 'other', label: 'Other' },
]

const inputCls =
  't-num h-7 w-full min-w-0 rounded-control bg-surface-2 px-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none placeholder:text-ink-3 focus:shadow-[inset_0_0_0_1px_var(--selection)]'

function errorText(e: unknown) {
  return String(e instanceof Error ? e.message : e)
}

/** What a token looks like in a list: a swatch for colours (split light | dark when it has a
 * dark value), a sample for the rest. Always one 16 px slot, so names line up. */
function TokenPreview({ t }: { t: Token }) {
  if (t.kind === 'color')
    return (
      <span
        className="checker size-4 shrink-0 rounded-[4px] shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--text)_14%,transparent)]"
        style={{ background: t.dark ? `linear-gradient(135deg, ${t.light} 50%, ${t.dark} 50%)` : t.light }}
        aria-hidden
      />
    )
  if (t.kind === 'shadow')
    return <span className="size-4 shrink-0 rounded-[4px] bg-surface" style={{ boxShadow: t.light }} aria-hidden />
  const glyph = t.kind === 'dimension' ? '↔' : t.kind === 'number' ? '#' : t.kind === 'font' ? 'Aa' : '·'
  return (
    <span className="flex size-4 shrink-0 items-center justify-center text-[10px] text-ink-3" aria-hidden>
      {glyph}
    </span>
  )
}

/** Adds or edits one token. */
function TokenEditor({
  project,
  token,
  typography,
  onDone,
}: {
  project: string
  token: Token | null
  typography?: boolean
  onDone: () => void
}) {
  const [d, setD] = useState<Token_Deserialize>(
    token ?? (typography ? { name: 'type-body', kind: 'typography' } : { name: '', kind: 'color', light: '' }),
  )
  const [ty, setTy] = useState(
    token?.typography ?? { family: 'Inter', size: '15px', weight: '400', lineHeight: '1.5', tracking: '' },
  )
  const [dark, setDark] = useState(Boolean(token?.dark))
  const [error, setError] = useState<string | null>(null)
  const isType = d.kind === 'typography'
  const modes = useSystem(project).modes
  const save = async () => {
    try {
      const t: Token_Deserialize = isType
        ? { ...d, typography: ty }
        : {
            ...d,
            dark: dark ? (d.dark ?? '') || null : null,
            modes: Object.fromEntries(Object.entries(d.modes ?? {}).filter(([, v]) => v?.trim())),
          }
      await changeDesign(project, () => designApi.putToken(project, t, token?.name ?? null))
      onDone()
    } catch (e) {
      setError(errorText(e))
    }
  }
  const remove = async () => {
    if (!token) return
    await changeDesign(project, () => designApi.removeToken(project, token.name))
    onDone()
  }
  const wide = !isType && modes.length > 0
  const field = (label: string, el: React.ReactNode) => (
    // biome-ignore lint/a11y/noLabelWithoutControl: the control is the child passed in
    <label className={cx('grid items-center gap-2', wide ? 'grid-cols-[84px_1fr]' : 'grid-cols-[64px_1fr]')}>
      <span className="t-secondary truncate text-[11.5px] text-ink-3" title={label}>
        {label}
      </span>
      {el}
    </label>
  )
  return (
    <form
      className="flex w-[268px] flex-col gap-2 p-3"
      onSubmit={(e) => {
        e.preventDefault()
        void save()
      }}
      data-token-editor
    >
      <div className="t-label mb-0.5 text-ink">{token ? 'Edit token' : isType ? 'New text style' : 'New token'}</div>
      {field(
        'Name',
        <input
          className={inputCls}
          value={d.name}
          placeholder="brand-ink"
          aria-label="Token name"
          ref={(el) => {
            if (el && !token && document.activeElement?.tagName !== 'INPUT') el.focus()
          }}
          onChange={(e) => {
            setD({ ...d, name: e.target.value })
            setError(null)
          }}
        />,
      )}
      {!isType &&
        field(
          'Kind',
          <Choice label="Token kind" value={d.kind} options={KINDS} onChange={(kind) => setD({ ...d, kind })} />,
        )}
      {isType ? (
        <>
          {field(
            'Family',
            <input
              className={inputCls}
              aria-label="Font family"
              value={ty.family}
              onChange={(e) => setTy({ ...ty, family: e.target.value })}
            />,
          )}
          <div className="grid grid-cols-2 gap-2">
            {field(
              'Size',
              <input
                className={inputCls}
                aria-label="Font size"
                value={ty.size}
                onChange={(e) => setTy({ ...ty, size: e.target.value })}
              />,
            )}
            {field(
              'Weight',
              <input
                className={inputCls}
                aria-label="Font weight"
                value={ty.weight}
                onChange={(e) => setTy({ ...ty, weight: e.target.value })}
              />,
            )}
            {field(
              'Line',
              <input
                className={inputCls}
                aria-label="Line height"
                value={ty.lineHeight}
                onChange={(e) => setTy({ ...ty, lineHeight: e.target.value })}
              />,
            )}
            {field(
              'Tracking',
              <input
                className={inputCls}
                aria-label="Letter spacing"
                placeholder="normal"
                value={ty.tracking ?? ''}
                onChange={(e) => setTy({ ...ty, tracking: e.target.value })}
              />,
            )}
          </div>
          <div
            className="truncate rounded-control bg-surface-2 px-2 py-2 text-ink shadow-[inset_0_0_0_1px_var(--hairline)]"
            style={{
              fontFamily: `"${ty.family}"`,
              fontSize: ty.size,
              fontWeight: ty.weight as React.CSSProperties['fontWeight'],
              lineHeight: ty.lineHeight,
              letterSpacing: ty.tracking || undefined,
            }}
          >
            The quick brown fox
          </div>
        </>
      ) : (
        <>
          {field(
            dark ? 'Light' : 'Value',
            <input
              className={inputCls}
              aria-label={dark ? 'Light value' : 'Value'}
              placeholder={d.kind === 'color' ? '#1b1b1f or oklch(…)' : d.kind === 'dimension' ? '16px' : ''}
              value={d.light ?? ''}
              onChange={(e) => {
                setD({ ...d, light: e.target.value })
                setError(null)
              }}
            />,
          )}
          {dark &&
            field(
              'Dark',
              <input
                className={inputCls}
                aria-label="Dark value"
                value={d.dark ?? ''}
                onChange={(e) => setD({ ...d, dark: e.target.value })}
              />,
            )}
          {modes.map((m: Mode) => (
            <Fragment key={m.id}>
              {field(
                m.name,
                <input
                  className={inputCls}
                  aria-label={`${m.name} value`}
                  placeholder={d.light || 'As light'}
                  value={d.modes?.[m.id] ?? ''}
                  onChange={(e) => {
                    setD({ ...d, modes: { ...d.modes, [m.id]: e.target.value } })
                    setError(null)
                  }}
                />,
              )}
            </Fragment>
          ))}
          <label className="flex items-center gap-2 text-[12px] text-ink-2">
            <input
              type="checkbox"
              checked={dark}
              onChange={(e) => setDark(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            A different value in dark frames
          </label>
        </>
      )}
      {field(
        'Group',
        <input
          className={inputCls}
          aria-label="Group"
          placeholder="Optional"
          value={d.group ?? ''}
          onChange={(e) => setD({ ...d, group: e.target.value })}
        />,
      )}
      {error && (
        <p role="alert" className="text-[11.5px] text-danger">
          {error}
        </p>
      )}
      <div className="mt-1 flex items-center gap-2">
        {token && (
          <Button size="sm" variant="ghost" onClick={() => void remove()} className="text-danger">
            Delete
          </Button>
        )}
        <span className="flex-1" />
        <Button size="sm" variant="secondary" onClick={onDone}>
          Cancel
        </Button>
        <Button size="sm" variant="accent" type="submit">
          {token ? 'Save' : 'Add'}
        </Button>
      </div>
    </form>
  )
}

/** A row that opens its editor in a popover; `null` token = the add button. */
function Editable({
  project,
  token,
  typography,
  children,
}: {
  project: string
  token: Token | null
  typography?: boolean
  children: (open: boolean) => React.ReactNode
}) {
  const [open, setOpen] = useState(false)
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>{children(open)}</Popover.Trigger>
      <Popover.Portal>
        <Popover.Content side="left" align="start" sideOffset={12} className="pop island z-50">
          {open && (
            <TokenEditor project={project} token={token} typography={typography} onDone={() => setOpen(false)} />
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

function AddButton({ label, ...rest }: { label: string } & React.ButtonHTMLAttributes<HTMLButtonElement>) {
  return <IconButton icon={I.plus} label={label} iconSize={14} className="-my-1 size-6!" {...rest} />
}

/** A token's value as people read it: a font stack by its first family, unquoted. */
function tokenValue(t: Token): string {
  if (t.kind !== 'font') return t.light
  return (t.light.split(',')[0] ?? t.light).replace(/["']/g, '').trim()
}

/** A group's name for people: `taste-eval-taste-1` reads "Eval taste 1". */
function groupLabel(g: string): string {
  const s = g
    .replace(/^taste-/, '')
    .replace(/[-_]+/g, ' ')
    .trim()
  return s ? s.charAt(0).toUpperCase() + s.slice(1) : 'Tokens'
}

/** What the tokens of one group share at the start of their names (up to a dash), to leave out. */
function sharedPrefix(names: string[]): string {
  if (names.length < 2) return ''
  let p = names[0] ?? ''
  for (const n of names) while (p && !n.startsWith(p)) p = p.slice(0, -1)
  const cut = p.lastIndexOf('-')
  return cut > 0 ? p.slice(0, cut + 1) : ''
}

/**
 * The project's tokens, calm when there are many (D-208): one group per section that folds, its
 * colours as a palette of swatches (name and value read out under them on hover or focus), its
 * other tokens as short rows. Names inside a group drop the prefix they all share. With several
 * groups only the first starts open; a folded group shows its colours as a strip.
 */
function TokenRows({ project, tokens }: { project: string; tokens: Token[] }) {
  const groups = new Map<string, Token[]>()
  for (const t of tokens) {
    const g = t.group ?? ''
    groups.set(g, [...(groups.get(g) ?? []), t])
  }
  const list = [...groups]
  const [open, setOpen] = useState<Set<string>>(() => new Set(list.slice(0, 1).map(([g]) => g)))
  const many = list.length > 1
  return (
    <div className="-mx-2 flex flex-col gap-1">
      {list.map(([g, items]) => {
        const shown = !many || open.has(g)
        const prefix = sharedPrefix(items.map((t) => t.name))
        const toggle = () =>
          setOpen((s) => {
            const n = new Set(s)
            if (n.has(g)) n.delete(g)
            else n.add(g)
            return n
          })
        return (
          <TokenGroup
            key={g || '_'}
            project={project}
            title={g ? groupLabel(g) : many ? 'Ungrouped' : null}
            items={items}
            prefix={prefix}
            shown={shown}
            onToggle={many ? toggle : undefined}
          />
        )
      })}
    </div>
  )
}

function TokenGroup({
  project,
  title,
  items,
  prefix,
  shown,
  onToggle,
}: {
  project: string
  title: string | null
  items: Token[]
  prefix: string
  shown: boolean
  onToggle?: () => void
}) {
  const colours = items.filter((t) => t.kind === 'color')
  const rest = items.filter((t) => t.kind !== 'color')
  const [read, setRead] = useState<Token | null>(null)
  const short = (n: string) => (prefix && n.startsWith(prefix) && n.length > prefix.length ? n.slice(prefix.length) : n)
  return (
    <div className="flex flex-col">
      {title && (
        <button
          type="button"
          aria-expanded={onToggle ? shown : undefined}
          disabled={!onToggle}
          onClick={onToggle}
          className="group/tg flex h-7 w-full min-w-0 items-center gap-1.5 rounded-control px-2 text-left outline-none enabled:hover:bg-[var(--hover)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]"
        >
          {onToggle && (
            <I.chevronRight
              size={12}
              className={cx('shrink-0 text-ink-3 transition-transform motion', shown && 'rotate-90')}
            />
          )}
          <span className="min-w-0 truncate text-[12px] font-medium text-ink-2">{title}</span>
          <span className="t-num shrink-0 text-[11px] text-ink-3">{items.length}</span>
          {!shown && colours.length > 0 && (
            <span className="token-strip ml-auto flex shrink-0 overflow-hidden rounded-[4px]" aria-hidden>
              {colours.slice(0, 8).map((t) => (
                <span key={t.name} className="h-3 w-2.5" style={{ background: t.light }} />
              ))}
            </span>
          )}
        </button>
      )}
      {shown && (
        <div className={cx('flex flex-col gap-1.5 px-2 pb-2', title && 'pt-1')}>
          {colours.length > 0 && (
            <div className="flex flex-col gap-1.5">
              <div className="grid grid-cols-[repeat(auto-fill,minmax(26px,1fr))] gap-1.5">
                {colours.map((t) => (
                  <Editable key={t.name} project={project} token={t}>
                    {(open) => (
                      <button
                        type="button"
                        data-token={t.name}
                        aria-label={`${t.name}, ${t.light}${t.dark ? `, dark ${t.dark}` : ''}`}
                        onPointerEnter={() => setRead(t)}
                        onPointerLeave={() => setRead((r) => (r === t ? null : r))}
                        onFocus={() => setRead(t)}
                        onBlur={() => setRead((r) => (r === t ? null : r))}
                        className={cx(
                          'token-chip checker aspect-square w-full rounded-[6px] outline-none',
                          open && 'token-chip-open',
                        )}
                        style={{
                          background: t.dark ? `linear-gradient(135deg, ${t.light} 50%, ${t.dark} 50%)` : t.light,
                        }}
                      />
                    )}
                  </Editable>
                ))}
              </div>
              {/* The read-out: the swatch under the pointer or focus, by name and value. */}
              <div className="flex h-4 min-w-0 items-center gap-2 text-[11px] leading-4" aria-live="polite">
                {read ? (
                  <>
                    <span className="min-w-0 truncate text-ink">{short(read.name)}</span>
                    <span className="t-num ml-auto shrink-0 text-ink-3">
                      {read.light}
                      {read.dark ? ` · ${read.dark}` : ''}
                    </span>
                  </>
                ) : (
                  <span className="text-ink-3">
                    {colours.length} colour{colours.length === 1 ? '' : 's'}
                  </span>
                )}
              </div>
            </div>
          )}
          {rest.length > 0 && (
            <div className="-mx-2 flex flex-col">
              {rest.map((t) => (
                <Editable key={t.name} project={project} token={t}>
                  {(open) => (
                    <button
                      type="button"
                      data-token={t.name}
                      title={t.name}
                      className={cx(
                        'flex h-7 w-full min-w-0 items-center gap-2 rounded-control px-2 text-left outline-none hover:bg-[var(--hover)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]',
                        open && 'bg-[var(--press)]',
                      )}
                    >
                      <TokenPreview t={t} />
                      <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{short(t.name)}</span>
                      <span className="t-num max-w-[50%] shrink-0 truncate text-[11px] text-ink-3">
                        {tokenValue(t)}
                      </span>
                    </button>
                  )}
                </Editable>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  )
}

function ScreensSection({ project, screens }: { project: string; screens: Screen[] }) {
  const [error, setError] = useState<string | null>(null)
  const save = async (next: Screen[]) => {
    try {
      setError(null)
      await changeDesign(project, () => designApi.setScreens(project, next))
    } catch (e) {
      setError(errorText(e))
    }
  }
  const edit = (i: number, patch: Partial<Screen>) =>
    void save(screens.map((s, j) => (j === i ? { ...s, ...patch } : s)))
  return (
    <Section
      title="Screens"
      count={screens.length}
      collapsible
      action={
        <AddButton
          label="Add a screen"
          onClick={() =>
            void save([
              ...screens,
              {
                id: `screen-${Date.now().toString(36)}`,
                name: 'Wide',
                width: 1920,
                height: 1080,
                order: screens.length,
              },
            ])
          }
        />
      }
    >
      <div className="screen-list overflow-hidden rounded-[9px]" data-screens>
        {screens.map((s, i) => (
          <div key={s.id} className="screen-row group flex h-9 items-center gap-1 pr-1 pl-1">
            <input
              className="screen-input h-7 min-w-0 flex-1 rounded-[6px] px-2 text-[12px] text-ink"
              aria-label="Screen name"
              defaultValue={s.name}
              onBlur={(e) => e.target.value.trim() !== s.name && edit(i, { name: e.target.value.trim() })}
            />
            <input
              className="screen-input h-7 w-[50px] rounded-[6px] px-1.5 text-right font-mono text-[11.5px] text-ink-2 tabular-nums"
              aria-label={`${s.name} width`}
              inputMode="numeric"
              defaultValue={String(s.width ?? '')}
              onBlur={(e) => {
                const w = Number(e.target.value)
                if (Number.isFinite(w) && w !== s.width) edit(i, { width: w })
              }}
            />
            <span aria-hidden className="text-[11px] text-ink-3">
              ×
            </span>
            <input
              className="screen-input h-7 w-[50px] rounded-[6px] px-1.5 font-mono text-[11.5px] text-ink-2 tabular-nums"
              aria-label={`${s.name} height`}
              inputMode="numeric"
              defaultValue={String(s.height ?? '')}
              onBlur={(e) => {
                const h = Number(e.target.value)
                if (Number.isFinite(h) && h !== s.height) edit(i, { height: h })
              }}
            />
            <IconButton
              icon={I.close}
              iconSize={12}
              label={`Remove ${s.name}`}
              className="size-6! opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"
              onClick={() => void save(screens.filter((_, j) => j !== i))}
            />
          </div>
        ))}
      </div>
      <div className="mt-1.5">{error && <p className="text-[11.5px] text-danger">{error}</p>}</div>
    </Section>
  )
}

function ThemeSection({ project }: { project: string }) {
  const [note, setNote] = useState<string | null>(null)
  const [replace, setReplace] = useState<'merge' | 'replace'>('merge')
  const copy = async () => {
    const text = await designApi.copyTheme(project)
    await navigator.clipboard.writeText(text)
    setNote('Theme copied. Paste it into another project.')
  }
  const paste = async () => {
    try {
      const text = await navigator.clipboard.readText()
      const removed = await changeDesign(project, () => designApi.pasteTheme(project, text, replace === 'replace'))
      setNote(removed.length ? `Theme pasted; removed ${removed.length} tokens it lacked.` : 'Theme pasted.')
    } catch (e) {
      setNote(errorText(e))
    }
  }
  return (
    <Section title="Theme" collapsible>
      <div className="flex flex-col gap-3" data-theme-section>
        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={() => void copy()}
            className="theme-tile flex flex-col items-start gap-2 rounded-[10px] p-2.5 text-left"
          >
            <I.copy size={15} className="text-ink-2" />
            <span>
              <span className="block text-[12px] font-medium text-ink">Copy theme</span>
              <span className="block text-[11px] leading-[14px] text-ink-3">Tokens and styles</span>
            </span>
          </button>
          <button
            type="button"
            onClick={() => void paste()}
            className="theme-tile flex flex-col items-start gap-2 rounded-[10px] p-2.5 text-left"
          >
            <I.import size={15} className="text-ink-2" />
            <span>
              <span className="block text-[12px] font-medium text-ink">Paste theme</span>
              <span className="block text-[11px] leading-[14px] text-ink-3">
                {replace === 'replace' ? 'Replaces tokens' : 'Merges tokens'}
              </span>
            </span>
          </button>
        </div>
        <SwitchRow
          label="Replace on paste"
          hint="Drop tokens the pasted theme doesn't have."
          checked={replace === 'replace'}
          onChange={(v) => setReplace(v ? 'replace' : 'merge')}
        />
        {note && (
          <p role="status" className="t-secondary text-ink-2">
            {note}
          </p>
        )}
      </div>
    </Section>
  )
}

/** The inspector with nothing selected: the project's design system. */
export function SystemPanel() {
  const project = useDoc((s) => s.project?.id ?? null)
  const system = useSystem(project)
  if (!project) return null
  const plain = system.tokens.filter((t) => t.kind !== 'typography')
  const styles = system.tokens.filter((t) => t.kind === 'typography')
  return (
    <div data-system-panel>
      <Section
        title="Tokens"
        count={plain.length}
        action={
          <Editable project={project} token={null}>
            {() => <IconButton icon={I.plus} label="Add a token" iconSize={14} className="-my-1 size-6!" />}
          </Editable>
        }
      >
        {plain.length ? (
          <TokenRows project={project} tokens={plain} />
        ) : (
          <p className="text-[12px] leading-[18px] text-ink-3">
            Colours, spacing and radii every frame can use. Add one here or with “Add as token” in any colour.
          </p>
        )}
      </Section>
      <Section
        title="Text styles"
        count={styles.length}
        action={
          <Editable project={project} token={null} typography>
            {() => <IconButton icon={I.plus} label="Add a text style" iconSize={14} className="-my-1 size-6!" />}
          </Editable>
        }
      >
        {styles.length ? (
          <div className="-mx-2 flex flex-col">
            {styles.map((t) => (
              <Editable key={t.name} project={project} token={t} typography>
                {(open) => (
                  <button
                    type="button"
                    data-token={t.name}
                    className={cx(
                      'flex h-8 w-full min-w-0 items-center gap-2 rounded-control px-2 text-left outline-none hover:bg-[var(--hover)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]',
                      open && 'bg-[var(--press)]',
                    )}
                  >
                    <span
                      className="w-6 shrink-0 text-[14px] text-ink"
                      style={{
                        fontFamily: `"${t.typography?.family}"`,
                        fontWeight: Number(t.typography?.weight) || 400,
                      }}
                      aria-hidden
                    >
                      Ag
                    </span>
                    <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{t.name}</span>
                    <span className="t-num shrink-0 text-[11px] text-ink-3">
                      {t.typography?.size}/{t.typography?.lineHeight}
                    </span>
                  </button>
                )}
              </Editable>
            ))}
          </div>
        ) : (
          <p className="text-[12px] leading-[18px] text-ink-3">Named type: family, size, weight, line and tracking.</p>
        )}
      </Section>
      <ModesSection project={project} modes={system.modes} />
      <ScreensSection project={project} screens={system.screens} />
      <ThemeSection project={project} />
      <TastesSection project={project} tastes={system.tastes} />
      <LibrariesSection
        project={project}
        libraries={system.libraries}
        own={system.components.filter((c) => !c.library).length}
      />
    </div>
  )
}

/** Libraries across projects (D-158): publish this one, subscribe to others, take updates. */
function LibrariesSection({ project, libraries, own }: { project: string; libraries: Library[]; own: number }) {
  const [path, setPath] = useState('')
  const [note, setNote] = useState<string | null>(null)
  const [updates, setUpdates] = useState<LibraryUpdate[]>([])
  const refresh = () => void componentsApi.updates(project).then(setUpdates, () => setUpdates([]))
  // biome-ignore lint/correctness/useExhaustiveDependencies: look again when the list changes
  useEffect(refresh, [project, libraries.length])
  const fail = (e: unknown) => setNote(String(e instanceof Error ? e.message : e))
  return (
    <Section title="Libraries" count={libraries.length} collapsible={libraries.length === 0 && updates.length === 0}>
      <div className="space-y-2.5" data-libraries>
        {updates.map((u) => (
          <div
            key={u.library}
            data-library-update={u.name}
            className="space-y-1.5 rounded-[10px] bg-accent-subtle/60 p-2.5 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--accent)_22%,transparent)]"
          >
            <div className="flex items-center gap-2">
              <span className="min-w-0 flex-1 truncate text-[12.5px] font-medium text-ink">Updates in {u.name}</span>
              <span className="t-num text-[11px] text-ink-3">
                v{u.from} → v{u.to}
              </span>
            </div>
            <ul className="text-[11.5px] leading-[16px] text-ink-2">
              {u.changed.length > 0 && <li>Changed: {u.changed.join(', ')}</li>}
              {u.added.length > 0 && <li>New: {u.added.join(', ')}</li>}
              {u.removed.length > 0 && <li>Removed (instances detach): {u.removed.join(', ')}</li>}
              {u.tokens.length > 0 && <li>Tokens: {u.tokens.join(', ')}</li>}
            </ul>
            <div className="flex justify-end">
              <Button
                size="sm"
                variant="accent"
                onClick={() =>
                  void changeDesign(project, () => componentsApi.accept(project, u.library)).then(refresh, fail)
                }
              >
                Accept update
              </Button>
            </div>
          </div>
        ))}
        {libraries.map((l) => (
          <div key={l.id} className="flex h-7 items-center gap-2 px-1">
            <I.assets size={13} className="shrink-0 text-ink-3" />
            <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{l.name}</span>
            <span className="t-num text-[11px] text-ink-3">v{l.version}</span>
          </div>
        ))}
        <form
          className="flex gap-1.5"
          onSubmit={(e) => {
            e.preventDefault()
            if (!path.trim()) return
            void changeDesign(project, () => componentsApi.subscribe(project, path.trim())).then(() => {
              setPath('')
              setNote(null)
            }, fail)
          }}
        >
          <input
            aria-label="Library folder"
            placeholder="Another project's folder"
            className="h-7 min-w-0 flex-1 rounded-control bg-surface-2 px-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none placeholder:text-ink-3 focus:shadow-[inset_0_0_0_1px_var(--selection)]"
            value={path}
            onChange={(e) => setPath(e.target.value)}
          />
          <Button size="sm" type="submit">
            Subscribe
          </Button>
        </form>
        <Button
          size="sm"
          variant="ghost"
          icon={I.share}
          className="w-full"
          disabled={own === 0}
          onClick={() =>
            void componentsApi
              .publish(project)
              .then(
                (r) => setNote(`Published ${r.components} component${r.components === 1 ? '' : 's'} as v${r.version}.`),
                fail,
              )
          }
        >
          Publish this project as a library
        </Button>
        {note && <p className="text-[11px] text-ink-3">{note}</p>}
      </div>
    </Section>
  )
}

const linkOf = (n: NodeData, k: string) => n.link?.find(([key]) => key === k)?.[1] ?? null

/** Pins a frame as a reference agents study first ("more like this", D-157). */
function PinRow({ node }: { node: NodeData }) {
  const project = useDoc((s) => s.project?.id ?? null)
  const page = useDoc((s) => s.pageId)
  const pinned = useProjectMemory(project).pins.some((p) => p.frame === node.id)
  if (!project || !page) return null
  return (
    <Prop label="Reference">
      <Button
        size="sm"
        variant={pinned ? 'secondary' : 'ghost'}
        icon={I.pin}
        className="w-full justify-start"
        aria-pressed={pinned}
        onClick={() =>
          void changeMemory(project, () =>
            pinned
              ? memoryApi.remove(project, 'pins', `pin-${node.id}`)
              : memoryApi.pin(project, { page, frame: node.id, name: node.name ?? 'Frame', note: null }),
          )
        }
      >
        {pinned ? 'Pinned' : 'Pin as reference'}
      </Button>
    </Prop>
  )
}

/** A frame's screen and theme. */
export function FrameSystem({ node }: { node: NodeData }) {
  const project = useDoc((s) => s.project?.id ?? null)
  const system = useSystem(project)
  const screen = linkOf(node, 'screen')
  const theme = linkOf(node, 'theme') ?? 'light'
  const setLink = (link: Record<string, string | null>) =>
    void useDoc.getState().ops(node.id, [{ op: 'set_link', ids: [node.id], link }])
  return (
    <>
      <Prop label="Screen">
        <Choice
          label="Screen"
          value={screen}
          placeholder="Free size"
          options={[
            { value: '', label: 'Free size' },
            ...system.screens.map((s) => ({ value: s.id, label: s.name, hint: String(s.width) })),
          ]}
          onChange={(id) => {
            const s = system.screens.find((x) => x.id === id)
            setLink({ screen: id || null })
            if (s && node.frame) {
              const b = node.frame
              void useDoc.getState().updateFrame(node.id, { x: b.x ?? 0, y: b.y ?? 0, w: s.width ?? 0, h: b.h ?? 0 })
            }
          }}
        />
      </Prop>
      <PinRow node={node} />
      {system.tastes.length > 0 && (
        <Prop label="Taste">
          <Choice
            label="Frame taste"
            value={linkOf(node, 'taste') ?? ''}
            placeholder="Project's"
            options={[
              { value: '', label: "Project's", hint: system.tastes.find((t) => t.active)?.name ?? 'none' },
              ...system.tastes.map((t) => ({ value: t.id, label: t.name })),
            ]}
            onChange={(id) => setLink({ taste: id || null })}
          />
        </Prop>
      )}
      <Prop label={system.modes.length ? 'Mode' : 'Theme'}>
        {system.modes.length ? (
          <Choice
            label="Frame mode"
            value={theme}
            onChange={(t) => setLink({ theme: t === 'light' ? null : t })}
            options={[
              { value: 'light', label: 'Light' },
              { value: 'dark', label: 'Dark' },
              ...system.modes.map((m) => ({ value: m.id, label: m.name })),
            ]}
          />
        ) : (
          <Segmented
            label="Frame theme"
            size="sm"
            stretch
            value={theme}
            onChange={(t) => setLink({ theme: t === 'light' ? null : t })}
            options={[
              { value: 'light', label: 'Light' },
              { value: 'dark', label: 'Dark' },
            ]}
          />
        )}
      </Prop>
    </>
  )
}

/** A text layer's style: applies a typography token's font and tracking together. */
export function TextStyleField({
  value,
  onApply,
}: {
  /** The layer's `font` declaration. */
  value: string | undefined
  onApply: (styles: Record<string, string | null>) => void
}) {
  const project = useDoc((s) => s.project?.id ?? null)
  const styles = useSystem(project).tokens.filter((t) => t.kind === 'typography')
  if (!styles.length) return null
  const current = /^var\(--([\w-]+)\)$/.exec(value ?? '')?.[1] ?? ''
  return (
    <Prop label="Style">
      <Choice
        label="Text style"
        value={current}
        placeholder="No style"
        options={[
          { value: '', label: 'No style' },
          ...styles.map((t) => ({ value: t.name, label: t.name, hint: t.typography?.size ?? '' })),
        ]}
        onChange={(name) =>
          onApply(
            name
              ? {
                  font: `var(--${name})`,
                  'letter-spacing': `var(--${name}-tracking)`,
                  'font-family': null,
                  'font-size': null,
                  'font-weight': null,
                  'line-height': null,
                }
              : { font: null, 'letter-spacing': null },
          )
        }
      />
    </Prop>
  )
}
