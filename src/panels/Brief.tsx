// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The Brief tab (BUILD §8 design memory, step 10; D-157): the project brief agents read and
 * update, the rules every agent follows (with proposals from the distiller and from agents
 * waiting for the user), style guides, frames pinned as references, and decisions.
 */

import { useEffect, useRef, useState } from 'react'
import { zoomToIds } from '../canvas/commands'
import { useSel } from '../canvas/selection'
import { BRIEF_TEMPLATE, changeMemory, memoryApi, type Rule, type StyleGuide, useProjectMemory } from '../design/memory'
import { useDoc } from '../doc/store'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Switch } from '../ui/kit'
import { Section } from './fields'

const area =
  'w-full resize-none rounded-control bg-surface-2 px-2.5 py-2 text-[12.5px] leading-[19px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none placeholder:text-ink-3 focus:shadow-[inset_0_0_0_1px_var(--selection)]'

const errorText = (e: unknown) => String(e instanceof Error ? e.message : e)

/** A quiet "add" row: a plus, then a field that shows its edge on hover and focus. */
function AddField({
  label,
  placeholder,
  value,
  onChange,
  onSubmit,
}: {
  label: string
  placeholder: string
  value: string
  onChange: (v: string) => void
  onSubmit: () => void
}) {
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        if (value.trim()) onSubmit()
      }}
    >
      <label className="add-field -mx-2 flex h-8 items-center gap-2 rounded-control px-2 text-ink-3">
        <I.plus size={13} className="shrink-0" />
        <input
          className="h-full min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none placeholder:text-ink-3"
          aria-label={label}
          placeholder={placeholder}
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
        {value.trim() && <span className="t-secondary shrink-0 text-ink-3">Enter</span>}
      </label>
    </form>
  )
}

/** A textarea that grows with its text, up to `max` px. */
function Grow({
  value,
  onChange,
  onBlur,
  label,
  placeholder,
  max = 420,
  minRows = 3,
}: {
  value: string
  onChange: (v: string) => void
  onBlur?: () => void
  label: string
  placeholder?: string
  max?: number
  minRows?: number
}) {
  const ref = useRef<HTMLTextAreaElement>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when the text changes
  useEffect(() => {
    const el = ref.current
    if (!el) return
    el.style.height = 'auto'
    el.style.height = `${Math.min(max, el.scrollHeight + 2)}px`
  }, [value, max])
  return (
    <textarea
      ref={ref}
      aria-label={label}
      rows={minRows}
      className={area}
      value={value}
      placeholder={placeholder}
      onChange={(e) => onChange(e.target.value)}
      onBlur={onBlur}
    />
  )
}

function BriefEditor({ project, text, by }: { project: string; text: string; by: string | null }) {
  const [draft, setDraft] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const save = async (v: string) => {
    if (timer.current) clearTimeout(timer.current)
    try {
      await changeMemory(project, () => memoryApi.setBrief(project, v))
      setError(null)
    } catch (e) {
      setError(errorText(e))
    }
  }
  const value = draft ?? text
  if (!value.trim() && draft === null)
    return (
      <div className="brief-empty flex flex-col items-center gap-3 rounded-[10px] px-4 py-4 text-center">
        <div>
          <p className="text-[12.5px] font-medium text-ink">What is this project for?</p>
          <p className="mt-1 text-[11.5px] leading-[16px] text-balance text-ink-3">
            Goals, audience and open questions. Every agent reads it each turn.
          </p>
        </div>
        <Button size="sm" variant="secondary" icon={I.plus} onClick={() => setDraft(BRIEF_TEMPLATE)}>
          Start a brief
        </Button>
      </div>
    )
  return (
    <div className="flex flex-col gap-1.5" data-brief>
      <Grow
        label="Project brief"
        max={300}
        value={value}
        minRows={8}
        onChange={(v) => {
          setDraft(v)
          if (timer.current) clearTimeout(timer.current)
          timer.current = setTimeout(() => void save(v), 900)
        }}
        onBlur={() => {
          if (draft !== null && draft !== text) void save(draft)
        }}
      />
      {error ? (
        <p className="text-[11px] text-danger">{error}</p>
      ) : (
        by &&
        by !== 'user:local' &&
        by !== 'user' && <p className="text-[11px] text-ink-3">Last written by {by.replace(/^agent:/, '')}</p>
      )}
    </div>
  )
}

function Proposal({ project, rule }: { project: string; rule: Rule }) {
  const [text, setText] = useState(rule.text)
  const [open, setOpen] = useState(false)
  const set = (status: 'approved' | 'dismissed') =>
    void changeMemory(project, () => memoryApi.setRule(project, rule.id, status, text !== rule.text ? text : null))
  return (
    <div
      className="flex flex-col gap-2 rounded-[10px] bg-accent-subtle/60 p-2.5 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--accent)_22%,transparent)]"
      data-proposal={rule.id}
    >
      <input
        className="w-full bg-transparent text-[12.5px] leading-[18px] font-medium text-ink outline-none"
        aria-label="Proposed rule"
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      <div className="flex items-center gap-1.5 text-[11px] text-ink-3">
        <span className="min-w-0 flex-1 truncate">
          {rule.source === 'distiller'
            ? (rule.why ?? 'From your feedback')
            : `Proposed by ${rule.source.replace(/^agent:/, '')}`}
        </span>
        {rule.evidence.length > 0 && (
          <button type="button" className="shrink-0 underline-offset-2 hover:underline" onClick={() => setOpen(!open)}>
            {open ? 'Hide' : 'Why'}
          </button>
        )}
      </div>
      {open && (
        <ul className="flex flex-col gap-1 border-l border-hairline pl-2 text-[11.5px] leading-[16px] text-ink-2">
          {rule.evidence.map((e) => (
            <li key={e}>“{e}”</li>
          ))}
        </ul>
      )}
      <div className="flex justify-end gap-1.5">
        <Button size="sm" variant="ghost" onClick={() => set('dismissed')}>
          Dismiss
        </Button>
        <Button size="sm" variant="accent" onClick={() => set('approved')}>
          Approve
        </Button>
      </div>
    </div>
  )
}

function RulesSection({ project, rules }: { project: string; rules: Rule[] }) {
  const [adding, setAdding] = useState('')
  const [note, setNote] = useState<string | null>(null)
  const proposed = rules.filter((r) => r.status === 'proposed')
  const approved = rules.filter((r) => r.status === 'approved')
  const look = async () => {
    const found = await changeMemory(project, () => memoryApi.distill(project))
    setNote(found.length ? null : 'Nothing you have said twice yet.')
  }
  return (
    <Section
      title="Rules"
      action={
        <IconButton
          icon={I.sparkles}
          iconSize={14}
          label="Look for rules in your feedback"
          className="-my-1 size-6!"
          onClick={() => void look()}
        />
      }
    >
      <div className="flex flex-col gap-2" data-rules>
        {proposed.map((r) => (
          <Proposal key={r.id} project={project} rule={r} />
        ))}
        {approved.length === 0 && proposed.length === 0 && (
          <p className="text-[11.5px] leading-[16px] text-ink-3">
            Every agent follows these. Beryl suggests them from feedback you repeat.
          </p>
        )}
        {approved.length > 0 && (
          <ol className="-mx-2 flex flex-col">
            {approved.map((r, i) => (
              <li
                key={r.id}
                className="group flex min-h-7 items-start gap-2 rounded-control px-2 py-1 hover:bg-[var(--hover)]"
              >
                <span className="t-num w-3 shrink-0 pt-px text-[11px] text-ink-3">{i + 1}</span>
                <span className="min-w-0 flex-1 text-[12px] leading-[17px] text-ink">{r.text}</span>
                <IconButton
                  icon={I.close}
                  iconSize={12}
                  label={`Remove rule ${i + 1}`}
                  className="-my-0.5 size-5! opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                  onClick={() => void changeMemory(project, () => memoryApi.remove(project, 'rules', r.id))}
                />
              </li>
            ))}
          </ol>
        )}
        <AddField
          label="Add a rule"
          placeholder="Add a rule"
          value={adding}
          onChange={setAdding}
          onSubmit={() =>
            void changeMemory(project, () => memoryApi.addRule(project, adding)).then(() => setAdding(''))
          }
        />
        {note && <p className="text-[11px] text-ink-3">{note}</p>}
      </div>
    </Section>
  )
}

function GuideRow({ project, guide }: { project: string; guide: StyleGuide }) {
  const [open, setOpen] = useState(false)
  const [text, setText] = useState(guide.text)
  const save = (patch: Partial<StyleGuide>) =>
    void changeMemory(project, () => memoryApi.putGuide(project, { ...guide, ...patch }))
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex h-7 items-center gap-2">
        <button
          type="button"
          aria-expanded={open}
          className="flex min-w-0 flex-1 items-center gap-1.5 text-left text-[12px] text-ink"
          onClick={() => setOpen(!open)}
        >
          <I.chevronDown
            size={12}
            className={cx('shrink-0 text-ink-3 transition-transform motion', !open && '-rotate-90')}
          />
          <span className="truncate">{guide.name}</span>
        </button>
        <Switch
          label={`${guide.name}: in every agent's context`}
          checked={guide.active}
          onChange={(v) => save({ active: v })}
        />
      </div>
      {open && (
        <div className="flex flex-col gap-1.5">
          <Grow
            label={`${guide.name} text`}
            value={text}
            onChange={setText}
            onBlur={() => text !== guide.text && save({ text })}
            placeholder="Brand rules, voice, do and don't…"
          />
          <div className="flex justify-end">
            <Button
              size="sm"
              variant="ghost"
              className="text-danger"
              onClick={() => void changeMemory(project, () => memoryApi.remove(project, 'guidelines', guide.id))}
            >
              Delete guide
            </Button>
          </div>
        </div>
      )}
    </div>
  )
}

export function BriefPanel() {
  const project = useDoc((s) => s.project?.id ?? null)
  const pageId = useDoc((s) => s.pageId)
  const mem = useProjectMemory(project)
  const [decision, setDecision] = useState('')
  if (!project) return null
  return (
    <div className="min-h-0 flex-1 overflow-auto" data-brief-panel>
      <section className="px-4 pt-4 pb-5">
        <h3 className="t-label mb-3 flex h-5 items-center text-ink">Brief</h3>
        <BriefEditor project={project} text={mem.brief.text} by={mem.brief.by} />
      </section>
      <RulesSection project={project} rules={mem.rules} />
      <Section
        title="Style guides"
        count={mem.guides.length}
        action={
          <IconButton
            icon={I.plus}
            iconSize={14}
            label="Add a style guide"
            className="-my-1 size-6!"
            onClick={() =>
              void changeMemory(project, () =>
                memoryApi.putGuide(project, { id: '', name: `Guide ${mem.guides.length + 1}`, text: '', active: true }),
              )
            }
          />
        }
      >
        {mem.guides.length ? (
          <div className="flex flex-col gap-1">
            {mem.guides.map((g) => (
              <GuideRow key={g.id} project={project} guide={g} />
            ))}
          </div>
        ) : (
          <p className="text-[11.5px] leading-[16px] text-ink-3">
            Named brand rules. Switched-on guides reach every agent.
          </p>
        )}
      </Section>
      <Section title="Pinned references" count={mem.pins.length}>
        {mem.pins.length ? (
          <div className="-mx-2 flex flex-col">
            {mem.pins.map((p) => (
              <div
                key={p.id}
                className="group flex h-8 items-center gap-2 rounded-control px-2 hover:bg-[var(--hover)]"
              >
                <I.frame size={14} className="shrink-0 text-ink-3" />
                <button
                  type="button"
                  className="min-w-0 flex-1 truncate text-left text-[12px] text-ink"
                  onClick={() => {
                    if (p.page !== pageId) return
                    useSel.getState().set([p.frame])
                    zoomToIds([p.frame])
                  }}
                >
                  {p.name}
                </button>
                <IconButton
                  icon={I.close}
                  iconSize={12}
                  label={`Unpin ${p.name}`}
                  className="size-5! opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                  onClick={() => void changeMemory(project, () => memoryApi.remove(project, 'pins', p.id))}
                />
              </div>
            ))}
          </div>
        ) : (
          <p className="text-[11.5px] leading-[16px] text-ink-3">
            Pin a frame as “more like this”; agents study it first.
          </p>
        )}
      </Section>
      <Section title="Decisions" count={mem.decisions.length} collapsible={mem.decisions.length > 4}>
        <div className="flex flex-col gap-2">
          {[...mem.decisions].reverse().map((d) => (
            <div key={d.id} className="group flex items-start gap-2">
              <div className="min-w-0 flex-1">
                <div className="text-[12px] leading-[17px] text-ink">{d.what}</div>
                {(d.why || d.by) && (
                  <div className="text-[11px] leading-[15px] text-ink-3">
                    {d.why}
                    {d.why && d.by ? ' · ' : ''}
                    {d.by?.replace(/^agent:/, '').replace(/^user:local$/, 'you')}
                  </div>
                )}
              </div>
              <IconButton
                icon={I.close}
                iconSize={12}
                label="Remove decision"
                className="size-5! opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                onClick={() => void changeMemory(project, () => memoryApi.remove(project, 'decisions', d.id))}
              />
            </div>
          ))}
          <AddField
            label="Record a decision"
            placeholder="Record a decision"
            value={decision}
            onChange={setDecision}
            onSubmit={() => {
              const [what, ...why] = decision.split(/\s+because\s+/i)
              if (!what?.trim()) return
              void changeMemory(project, () => memoryApi.decide(project, what, why.join(' because ') || null)).then(
                () => setDecision(''),
              )
            }}
          />
        </div>
      </Section>
    </div>
  )
}
