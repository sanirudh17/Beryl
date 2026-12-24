// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Components in the inspector (BUILD §11 Components, step 10; D-158). A main component shows its
 * definition: properties, variants, states, behaviour and code link. An instance shows its
 * properties, state, overrides (reset, or save them as a variant or a state), swap, detach and
 * "Try live". Any other layer offers "Create component" (Ctrl+Alt+K).
 */

import { useEffect, useState } from 'react'
import { zoomToIds } from '../canvas/commands'
import { sendToFrame } from '../canvas/FrameView'
import { useMeasure } from '../canvas/measure'
import { useSel } from '../canvas/selection'
import { BEHAVIOURS, cssVar, dialCss, link, overrides, range, STATES } from '../design/componentEngine'
import { type Component, type ComponentCodeSync, componentsApi } from '../design/components'
import { changeDesign, useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { layerName, type NodeData } from '../doc/types'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Kbd, Segmented } from '../ui/kit'
import { Choice, ColorField, Prop, Section, SliderField, TextField } from './fields'

type PropKind = 'variant' | 'boolean' | 'text' | 'swap' | 'number' | 'color'

const KINDS: { value: PropKind; label: string; hint: string; name: string }[] = [
  { value: 'variant', label: 'Variant', hint: 'a set of looks', name: 'Size' },
  { value: 'boolean', label: 'Toggle', hint: 'shows or hides', name: 'Show icon' },
  { value: 'text', label: 'Text', hint: 'changes the words', name: 'Label' },
  { value: 'number', label: 'Slider', hint: 'a number in a range', name: 'Roundness' },
  { value: 'color', label: 'Colour', hint: 'any colour', name: 'Accent' },
  { value: 'swap', label: 'Swap', hint: 'another component', name: 'Icon' },
]

/** What a slider or colour can drive on a layer. Agents can use the variable anywhere else. */
const DRIVES: Record<'number' | 'color', { value: string; label: string; range?: [number, number, number, string] }[]> =
  {
    number: [
      { value: 'border-radius', label: 'Corner radius', range: [0, 40, 1, 'px'] },
      { value: 'padding', label: 'Padding', range: [0, 64, 1, 'px'] },
      { value: 'gap', label: 'Gap', range: [0, 64, 1, 'px'] },
      { value: 'font-size', label: 'Text size', range: [10, 96, 1, 'px'] },
      { value: 'width', label: 'Width', range: [16, 800, 1, 'px'] },
      { value: 'height', label: 'Height', range: [16, 800, 1, 'px'] },
      { value: 'opacity', label: 'Opacity', range: [0, 1, 0.01, ''] },
      { value: 'rotate', label: 'Rotation', range: [-180, 180, 1, 'deg'] },
    ],
    color: [
      { value: 'background-color', label: 'Fill' },
      { value: 'color', label: 'Text and icons' },
      { value: 'border-color', label: 'Border' },
    ],
  }

const errorText = (e: unknown) => String(e instanceof Error ? e.message : e)
const toast = (text: string) => useDoc.getState().say(text, 'error')

/** Runs a component change, reloading the design system; failures become a toast. */
async function run<T>(project: string, f: () => Promise<T>): Promise<T | undefined> {
  try {
    return await changeDesign(project, f)
  } catch (e) {
    toast(errorText(e))
    return undefined
  }
}

/** Makes the selected layer a main component (Ctrl+Alt+K). */
export async function createComponentFromSelection() {
  const { project, pageId, nodes } = useDoc.getState()
  const id = useSel.getState().ids[0]
  const n = id ? nodes.get(id) : undefined
  if (!project || !pageId || !n || n.kind === 'frame') {
    toast('Select a layer inside a frame to make a component.')
    return
  }
  await run(project.id, () => componentsApi.create(project.id, pageId, n.id, null))
}

export function ComponentSection({ node }: { node: NodeData }) {
  const project = useDoc((s) => s.project?.id ?? null)
  const nodes = useDoc((s) => s.nodes)
  const system = useSystem(project)
  if (!project || node.kind === 'frame') return null
  const main = link(node, 'component')
  const inst = link(node, 'instance')
  if (main) {
    const c = system.components.find((x) => x.id === main)
    return c ? <MainSection project={project} c={c} node={node} /> : null
  }
  if (inst) {
    const c = system.components.find((x) => x.id === inst)
    return <InstanceSection project={project} c={c ?? null} node={node} all={system.components} />
  }
  // A layer inside an instance: say so, and offer its reset.
  let cur = node.parent ? nodes.get(node.parent) : undefined
  while (cur && !link(cur, 'instance')) cur = cur.parent ? nodes.get(cur.parent) : undefined
  if (cur) return <PartOfInstance project={project} node={node} root={cur} />
  let host = node.parent ? nodes.get(node.parent) : undefined
  while (host && !link(host, 'component')) host = host.parent ? nodes.get(host.parent) : undefined
  if (host) return <PartOfMain key={node.id} project={project} node={node} main={host} />
  return (
    <Section title="Component">
      <Button size="sm" icon={I.component} className="w-full" onClick={() => void createComponentFromSelection()}>
        Create component
        <Kbd className="ml-auto">Ctrl+Alt+K</Kbd>
      </Button>
    </Section>
  )
}

function PartOfMain({ project, node, main }: { project: string; node: NodeData; main: NodeData }) {
  const page = useDoc((s) => s.pageId)
  const slotName = link(node, 'slot') ?? ''
  const [draft, setDraft] = useState(slotName || (node.name?.toLowerCase().replace(/[^a-z0-9]+/g, '-') ?? 'children'))
  const canBeSlot = node.kind === 'el' && !VOID.has(node.tag)
  useEffect(() => {
    if (slotName) setDraft(slotName)
  }, [slotName])
  return (
    <Section title="Component layer">
      <p className="text-[12px] leading-[18px] text-ink-3">
        Inside main <span className="font-medium text-component">{layerName(main)}</span>.
        {slotName
          ? ` Marked as slot “${slotName}”: instances keep their own content here.`
          : ' Mark as a slot so instances can swap in custom content without detaching.'}
      </p>
      {canBeSlot && page && (
        <div className="space-y-1.5">
          {slotName ? (
            <>
              <TextField
                label="Slot name"
                value={slotName}
                onCommit={(v) => v && void run(project, () => componentsApi.setSlot(project, page, node.id, v))}
              />
              <Button
                size="sm"
                variant="ghost"
                className="w-full"
                onClick={() => void run(project, () => componentsApi.setSlot(project, page, node.id, null))}
              >
                Remove slot
              </Button>
            </>
          ) : (
            <div className="flex items-center gap-1.5">
              <input
                aria-label="Slot name"
                value={draft}
                placeholder="children, actions, media…"
                onChange={(e) => setDraft(e.target.value)}
                className="h-7 min-w-0 flex-1 rounded-control bg-surface-2 px-2 font-mono text-[11.5px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus:shadow-[inset_0_0_0_1px_var(--component)]"
              />
              <Button
                size="sm"
                variant="secondary"
                disabled={!draft.trim()}
                onClick={() => void run(project, () => componentsApi.setSlot(project, page, node.id, draft.trim()))}
              >
                Make slot
              </Button>
            </div>
          )}
        </div>
      )}
      <Button size="sm" variant="ghost" onClick={() => useSel.getState().set([main.id])}>
        Select main component
      </Button>
    </Section>
  )
}

function PartOfInstance({ project, node, root }: { project: string; node: NodeData; root: NodeData }) {
  const page = useDoc((s) => s.pageId)
  const ov = overrides(node)
  const slotName = link(node, 'slot')
  return (
    <Section title={slotName ? `Slot · ${slotName}` : 'Instance layer'}>
      <p className="text-[12px] leading-[18px] text-ink-3">
        Part of <span className="font-medium text-component">{layerName(root)}</span>.{' '}
        {slotName
          ? 'Drop or edit any content inside this slot — it stays preserved when the main updates.'
          : ov.length
            ? `${ov.length} override${ov.length > 1 ? 's' : ''} kept without detaching.`
            : 'Edits here become overrides without detaching.'}
      </p>
      <div className="flex gap-1.5">
        <Button size="sm" variant="ghost" onClick={() => useSel.getState().set([root.id])}>
          Select instance
        </Button>
        {ov.length > 0 && page && (
          <Button
            size="sm"
            variant="ghost"
            onClick={() => void run(project, () => componentsApi.reset(project, page, root.id, node.id))}
          >
            Reset layer
          </Button>
        )}
      </div>
    </Section>
  )
}

// ---------- a main component ----------

function MainSection({ project, c, node }: { project: string; c: Component; node: NodeData }) {
  const page = useDoc((s) => s.pageId)
  const nodes = useDoc((s) => s.nodes)
  const [adding, setAdding] = useState(false)
  const put = (patch: Partial<Component>) => run(project, () => componentsApi.put(project, { ...c, ...patch }))
  const layers = [...nodes.values()].filter((n) => {
    let cur: NodeData | undefined = n
    while (cur) {
      if (cur.id === c.main) return true
      cur = cur.parent ? nodes.get(cur.parent) : undefined
    }
    return false
  })
  const nameOf = (id: string) => {
    const n = nodes.get(id)
    return n ? layerName(n) : id
  }
  const place = async () => {
    if (!page || !node.parent) return
    const sibs = [...nodes.values()]
      .filter((n) => n.parent === node.parent)
      .sort((a, b) => (a.order < b.order ? -1 : 1))
    const at = sibs.findIndex((n) => n.id === node.id) + 1
    const id = await run(project, () =>
      componentsApi.createInstance(project, page, node.parent as string, c.id, at, []),
    )
    if (id) useSel.getState().set([id])
  }
  return (
    <>
      <Section
        title="Main component"
        action={
          <IconButton
            icon={I.plus}
            iconSize={14}
            label="Place an instance"
            className="-my-1 size-6!"
            onClick={() => void place()}
          />
        }
      >
        <div data-main-component={c.id} className="space-y-2.5">
          <TextField label="Name" value={c.name} onCommit={(v) => v && void put({ name: v })} />
          <TextField
            label="About"
            value={c.description ?? ''}
            placeholder="What it is for"
            onCommit={(v) => void put({ description: v })}
          />
          <Prop label="Behaviour">
            <Choice
              label="Behaviour"
              value={c.behaviour ?? 'none'}
              options={[
                { value: 'none', label: 'None' },
                ...BEHAVIOURS.map((b) => ({ value: b, label: b[0]?.toUpperCase() + b.slice(1) })),
              ]}
              onChange={(v) => void put({ behaviour: v === 'none' ? null : (v as Component['behaviour']) })}
            />
          </Prop>
        </div>
      </Section>
      <Section
        title="Properties"
        count={c.props.length}
        action={
          <IconButton
            icon={I.plus}
            iconSize={14}
            label="Add a property"
            className="-my-1 size-6!"
            onClick={() => setAdding(true)}
          />
        }
      >
        <div className="space-y-1.5" data-props>
          {c.props.length === 0 && !adding && (
            <p className="text-[12px] leading-[18px] text-ink-3">
              What an instance can change: looks, toggles, text, sliders, colours and swaps.
            </p>
          )}
          {c.props.map((p) => (
            <div
              key={p.name}
              className="group flex h-7 items-center gap-2 rounded-control px-1 hover:bg-[var(--hover)]"
            >
              <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{p.name}</span>
              <span className="t-secondary shrink-0 truncate text-ink-3">
                {p.kind === 'variant'
                  ? p.options.join(' · ')
                  : p.kind === 'number'
                    ? `${range(p).min} to ${range(p).max}${range(p).unit}`
                    : p.kind === 'color'
                      ? p.default
                      : `${p.kind} · ${p.targets.map(nameOf).join(', ')}`}
              </span>
              <IconButton
                icon={I.close}
                iconSize={12}
                label={`Remove property ${p.name}`}
                className="size-5! opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                onClick={() =>
                  void put({
                    props: c.props.filter((x) => x.name !== p.name),
                    variants: c.variants.filter((v) => !v.when.some(([k]) => k === p.name)),
                  })
                }
              />
            </div>
          ))}
          {adding && (
            <AddProp
              layers={layers}
              components={[]}
              onCancel={() => setAdding(false)}
              onAdd={async (p, drives) => {
                const ok = await put({ props: [...c.props, p] })
                if (ok && drives && node.root)
                  await useDoc
                    .getState()
                    .ops(node.root, [
                      { op: 'set_styles', id: drives.layer, styles: { [drives.css]: `var(${cssVar(p.name)})` } },
                    ])
                if (ok) setAdding(false)
              }}
            />
          )}
        </div>
      </Section>
      {(c.variants.length > 0 || c.states.length > 0) && (
        <Section title="Variants and states" collapsible count={c.variants.length + c.states.length}>
          <div className="space-y-1">
            {c.variants.map((v) => {
              const label = v.when.map(([k, x]) => `${k}=${x}`).join(', ')
              return (
                <div key={label} className="group flex h-7 items-center gap-2 px-1">
                  <I.instance size={12} className="shrink-0 text-ink-3" />
                  <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{label}</span>
                  <span className="t-secondary text-ink-3">
                    {v.deltas.length} layer{v.deltas.length === 1 ? '' : 's'}
                  </span>
                  <IconButton
                    icon={I.close}
                    iconSize={12}
                    label={`Remove variant ${label}`}
                    className="size-5! opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                    onClick={() => void put({ variants: c.variants.filter((x) => x !== v) })}
                  />
                </div>
              )
            })}
            {c.states.map((s) => (
              <div key={s.state} className="group flex h-7 items-center gap-2 px-1">
                <span className="size-2 shrink-0 rounded-full bg-accent" aria-hidden />
                <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{s.state}</span>
                <span className="t-secondary text-ink-3">state</span>
                <IconButton
                  icon={I.close}
                  iconSize={12}
                  label={`Remove state ${s.state}`}
                  className="size-5! opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                  onClick={() => void put({ states: c.states.filter((x) => x !== s) })}
                />
              </div>
            ))}
          </div>
        </Section>
      )}
      <Section title="Slots" collapsible count={layers.filter((l) => Boolean(link(l, 'slot'))).length}>
        <div className="space-y-1">
          {layers.filter((l) => Boolean(link(l, 'slot'))).length === 0 ? (
            <p className="text-[12px] leading-[18px] text-ink-3">
              Select any container inside this component and click{' '}
              <span className="font-medium text-ink-2">Make slot</span> to let instances pass custom children.
            </p>
          ) : (
            layers
              .filter((l) => Boolean(link(l, 'slot')))
              .map((l) => (
                <button
                  key={l.id}
                  type="button"
                  onClick={() => useSel.getState().set([l.id])}
                  className="flex h-7 w-full items-center gap-2 rounded-control px-1.5 text-left hover:bg-[var(--hover)]"
                >
                  <span className="font-mono text-[11px] text-component">{link(l, 'slot')}</span>
                  <span className="min-w-0 flex-1 truncate text-[11.5px] text-ink-3">{layerName(l)}</span>
                </button>
              ))
          )}
        </div>
      </Section>
      <div className="px-4 py-2">
        {inTauri && page && (
          <Button
            size="sm"
            variant="secondary"
            icon={I.grid}
            className="w-full"
            onClick={async () => {
              const res = await run(project, () => componentsApi.variantMatrix(project, page, c.id))
              if (res?.frameId) {
                useSel.getState().set([res.frameId])
                zoomToIds([res.frameId])
                useDoc.getState().say(`Created ${c.name} variant matrix (${res.instanceIds.length} variations)`, 'info')
              }
            }}
          >
            Explore variant matrix
          </Button>
        )}
      </div>
      <CodeSyncSection key={c.id} project={project} c={c} onPut={put} />
    </>
  )
}

function CodeSyncSection({
  project,
  c,
  onPut,
}: {
  project: string
  c: Component
  onPut: (patch: Partial<Component>) => Promise<Component | undefined>
}) {
  const [sync, setSync] = useState<ComponentCodeSync | null>(null)
  const [format, setFormat] = useState<'tailwind' | 'jsx'>('tailwind')
  const [showCode, setShowCode] = useState(false)
  const [busy, setBusy] = useState(false)
  const [copied, setCopied] = useState(false)
  // Writing over code Beryl did not generate waits for a second, explicit click.
  const [confirmReplace, setConfirmReplace] = useState(false)

  const refresh = async (fmt = format) => {
    if (!inTauri) return null
    setBusy(true)
    try {
      const res = await componentsApi.syncCode(project, c.id, fmt, c.code?.path ?? null, false, false)
      setSync(res)
      return res
    } catch (e) {
      toast(errorText(e))
      return null
    } finally {
      setBusy(false)
    }
  }

  // The preview follows the main: edits to it, or another file, show in the code and the diff.
  // biome-ignore lint/correctness/useExhaustiveDependencies: refresh reads the latest props
  useEffect(() => {
    setConfirmReplace(false)
    if (showCode) void refresh()
  }, [c.updated, c.code?.path])

  const writeBack = async (overwrite: boolean) => {
    if (!inTauri) return
    // The first click shows what will change; writing over hand-written code asks again.
    const preview = showCode && sync ? sync : await refresh()
    setShowCode(true)
    if (!preview) return
    if (preview.inSync) {
      useDoc.getState().say(`${preview.path} already matches ${c.name}`, 'info')
      return
    }
    if (preview.handWritten && !overwrite) {
      setConfirmReplace(true)
      return
    }
    setBusy(true)
    try {
      const res = await changeDesign(project, () =>
        componentsApi.syncCode(project, c.id, format, c.code?.path ?? null, true, overwrite),
      )
      setSync(res)
      setConfirmReplace(false)
      useDoc.getState().say(`Synced ${res.export} to ${res.path}`, 'info')
    } catch (e) {
      toast(errorText(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Section title="Code & Sync" collapsible count={c.code ? 1 : 0}>
      <div className="space-y-2.5">
        <p className="text-[12px] leading-[18px] text-ink-3">
          Generates typed React code with props, variants and slots, and syncs directly back to your linked repo.
        </p>
        <TextField
          label="File"
          value={c.code?.path ?? ''}
          placeholder={`src/components/${c.name.replace(/\W/g, '') || 'Component'}.tsx`}
          onCommit={(v) =>
            void onPut({
              code: v ? { path: v, export: c.code?.export || c.name.replace(/\W/g, ''), props: [] } : null,
            })
          }
        />
        {c.code && (
          <TextField
            label="Export"
            value={c.code.export}
            onCommit={(v) => v && c.code && void onPut({ code: { ...c.code, export: v } })}
          />
        )}
        {inTauri && (
          <div className="flex gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              icon={I.code}
              className="flex-1"
              disabled={busy}
              onClick={() => {
                const next = !showCode
                setShowCode(next)
                if (next) void refresh()
              }}
            >
              {showCode ? 'Hide code' : 'Preview code'}
            </Button>
            <Button size="sm" variant="accent" disabled={busy} onClick={() => void writeBack(false)}>
              Sync to code
            </Button>
          </div>
        )}
        {confirmReplace && sync && (
          <div className="space-y-1.5 rounded-[8px] bg-surface-2 p-2 shadow-[inset_0_0_0_1px_var(--hairline)]">
            <p className="text-[11.5px] leading-[17px] text-ink-2">
              {sync.path} holds code Beryl did not write. Syncing replaces it with {c.name}'s generated code (undo it in
              the Code tab).
            </p>
            <div className="flex gap-1.5">
              <Button size="sm" variant="ghost" className="flex-1" onClick={() => setConfirmReplace(false)}>
                Keep file
              </Button>
              <Button
                size="sm"
                variant="accent"
                className="flex-1"
                disabled={busy}
                onClick={() => void writeBack(true)}
              >
                Replace file
              </Button>
            </div>
          </div>
        )}
        {showCode && sync && (
          <div className="space-y-2">
            <div className="flex items-center justify-between gap-2">
              <Segmented<'tailwind' | 'jsx'>
                label="Code format"
                size="sm"
                value={format}
                options={[
                  { value: 'tailwind', label: 'Tailwind' },
                  { value: 'jsx', label: 'JSX' },
                ]}
                onChange={(f) => {
                  setFormat(f)
                  void refresh(f)
                }}
              />
              <Button
                size="sm"
                variant="ghost"
                icon={copied ? I.check : I.copy}
                onClick={() =>
                  void navigator.clipboard.writeText(sync.code).then(() => {
                    setCopied(true)
                    setTimeout(() => setCopied(false), 1400)
                  })
                }
              >
                {copied ? 'Copied' : 'Copy'}
              </Button>
            </div>
            {sync.diff && sync.existsInRepo && (
              <div className="max-h-[150px] overflow-auto rounded-[8px] bg-surface-2 p-2 font-mono text-[10.5px] leading-[15px] shadow-[inset_0_0_0_1px_var(--hairline)]">
                {sync.diff.split('\n').map((line, idx) => (
                  <div
                    // biome-ignore lint/suspicious/noArrayIndexKey: static diff lines
                    key={idx}
                    className={cx(
                      'whitespace-pre',
                      line.startsWith('+') && !line.startsWith('+++') && 'text-emerald-600 dark:text-emerald-400',
                      line.startsWith('-') && !line.startsWith('---') && 'text-rose-600 dark:text-rose-400',
                    )}
                  >
                    {line}
                  </div>
                ))}
              </div>
            )}
            <pre className="max-h-[200px] overflow-auto rounded-[8px] bg-surface-2 p-2.5 font-mono text-[10.5px] leading-[15px] whitespace-pre text-ink shadow-[inset_0_0_0_1px_var(--hairline)]">
              {sync.code}
            </pre>
          </div>
        )}
      </div>
    </Section>
  )
}

/** `rgb(1, 2, 3)` as `#010203`; anything see-through or wider stays as it is. */
const asHex = (c: string) => {
  const m = c.match(/^rgb\((\d+), (\d+), (\d+)\)$/)
  return m
    ? `#${m
        .slice(1)
        .map((n) => Number(n).toString(16).padStart(2, '0'))
        .join('')}`
    : c
}

function AddProp({
  layers,
  onAdd,
  onCancel,
}: {
  layers: NodeData[]
  components: Component[]
  onAdd: (p: Component['props'][number], drives?: { layer: string; css: string }) => void
  onCancel: () => void
}) {
  const [kind, setKind] = useState<PropKind>('variant')
  const [name, setName] = useState('')
  const [options, setOptions] = useState('')
  const [target, setTarget] = useState<string | null>(null)
  const dial = kind === 'number' || kind === 'color' ? kind : null
  const [drives, setDrives] = useState('')
  const [ends, setEnds] = useState<[string, string]>(['', ''])
  const drive = dial ? (DRIVES[dial].find((d) => d.value === drives) ?? DRIVES[dial][0]) : null
  const r = drive?.range ?? [0, 100, 1, '']
  const layer = target ? layers.find((l) => l.id === target) : undefined
  // What the layer shows now becomes the default, so adding the property changes nothing.
  const now = useMeasure((s) => (layer && drive ? s.computed.get(layer.id)?.[drive.value] : undefined))
  const [askId, askFrame, askCss] = [layer?.id, layer?.root, drive?.value]
  useEffect(() => {
    if (askId && askFrame && askCss) sendToFrame(askFrame, { t: 'computed', id: askId, props: [askCss] })
  }, [askId, askFrame, askCss])
  const addDial = () => {
    if (!dial || !drive || !layer || now == null) return
    const cur = Math.round((Number.parseFloat(now) || 0) * 100) / 100
    const end = (i: 0 | 1) => {
      const v = Number.parseFloat(ends[i])
      return Number.isFinite(v) ? v : r[i]
    }
    // A plain `background` holds the fill itself; a picture or gradient there stays.
    const fill = layer.style.find(([k]) => k === 'background')?.[1]
    const css = drive.value === 'background-color' && fill && !/gradient|url\(/.test(fill) ? 'background' : drive.value
    onAdd(
      {
        name: name.trim(),
        kind: dial,
        default: dial === 'number' ? String(cur) : asHex(now),
        options:
          dial === 'number' ? [String(Math.min(end(0), cur)), String(Math.max(end(1), cur)), String(r[2]), r[3]] : [],
        targets: [],
      },
      { layer: layer.id, css },
    )
  }
  const textLayers = layers.filter((l) => kind !== 'text' || l.kind === 'text')
  const submit = () => {
    const opts = options
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)
    const def = kind === 'variant' ? (opts[0] ?? '') : kind === 'boolean' ? 'true' : ''
    onAdd({
      name: name.trim(),
      kind,
      default: def,
      options: kind === 'variant' ? opts : [],
      targets: target ? [target] : [],
    })
  }
  return (
    <form
      className="space-y-2 rounded-[10px] bg-surface-2 p-2.5 shadow-[inset_0_0_0_1px_var(--hairline)]"
      data-add-prop
      onSubmit={(e) => {
        e.preventDefault()
        if (dial) addDial()
        else submit()
      }}
    >
      <Choice label="Property kind" value={kind} options={KINDS} onChange={setKind} />
      <input
        aria-label="Property name"
        placeholder={KINDS.find((k) => k.value === kind)?.name}
        className="h-7 w-full rounded-control bg-surface px-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus:shadow-[inset_0_0_0_1px_var(--selection)]"
        value={name}
        onChange={(e) => setName(e.target.value)}
      />
      {kind === 'variant' ? (
        <input
          aria-label="Values"
          placeholder="Values: sm, md, lg (the first is the default)"
          className="h-7 w-full rounded-control bg-surface px-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus:shadow-[inset_0_0_0_1px_var(--selection)]"
          value={options}
          onChange={(e) => setOptions(e.target.value)}
        />
      ) : (
        <Choice
          label="Acts on"
          value={target}
          placeholder="Choose the layer it acts on"
          options={textLayers.map((l) => ({
            value: l.id,
            label: layerName(l),
            hint: l.tag === '#text' ? 'text' : l.tag,
          }))}
          onChange={setTarget}
        />
      )}
      {dial && drive && (
        <Choice
          label="Changes"
          value={drive.value}
          options={DRIVES[dial].map((d) => ({ value: d.value, label: d.label }))}
          onChange={setDrives}
        />
      )}
      {dial === 'number' && (
        <div className="grid grid-cols-2 gap-1.5">
          {(['From', 'To'] as const).map((l, i) => (
            <TextField
              key={l}
              label={l}
              value={ends[i] || String(r[i])}
              onCommit={(v) => setEnds((e) => (i ? [e[0], v ?? ''] : [v ?? '', e[1]]))}
            />
          ))}
        </div>
      )}
      <div className="flex justify-end gap-1.5">
        <Button size="sm" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button size="sm" variant="accent" type="submit" disabled={!name.trim() || (!!dial && now == null)}>
          Add
        </Button>
      </div>
    </form>
  )
}

// ---------- an instance ----------

function InstanceSection({
  project,
  c,
  node,
  all,
}: {
  project: string
  c: Component | null
  node: NodeData
  all: Component[]
}) {
  const page = useDoc((s) => s.pageId)
  const nodes = useDoc((s) => s.nodes)
  const live = useUi((s) => s.liveFrame === node.root)
  const setLive = useUi((s) => s.setLiveFrame)
  if (!page) return null
  if (!c)
    return (
      <Section title="Instance">
        <p className="text-[12px] text-ink-3">Its component is gone.</p>
        <Button
          size="sm"
          icon={I.detach}
          onClick={() => void run(project, () => componentsApi.detach(project, page, node.id))}
        >
          Detach
        </Button>
      </Section>
    )
  const values = new Map((node.link ?? []).filter(([k]) => k.startsWith('prop:')).map(([k, v]) => [k.slice(5), v]))
  const state = link(node, 'state') ?? 'default'
  const sub: NodeData[] = []
  const walk = (id: string) => {
    const n = nodes.get(id)
    if (!n) return
    sub.push(n)
    for (const k of nodes.values()) if (k.parent === id) walk(k.id)
  }
  walk(node.id)
  const ovCount = sub.reduce((a, n) => a + overrides(n).length, 0)
  const setProp = (k: string, v: string | null) =>
    run(project, () => componentsApi.setProps(project, page, node.id, [[k, v]], null))
  const goToMain = async () => {
    const d = useDoc.getState()
    if (c.page !== d.pageId) await d.switchPage(c.page)
    useSel.getState().set([c.main])
    zoomToIds([c.main])
  }
  const variantProps = c.props.filter((p) => p.kind === 'variant')
  return (
    <Section
      title={`Instance of ${c.name}`}
      action={
        <IconButton
          icon={I.component}
          iconSize={14}
          label="Go to main component"
          className="-my-1 size-6!"
          onClick={() => void goToMain()}
        />
      }
    >
      <div className="space-y-2.5" data-instance={c.id}>
        {c.props.map((p) => {
          const v = values.get(p.name) ?? p.default
          if (p.kind === 'variant')
            return (
              <Prop key={p.name} label={p.name}>
                <Choice
                  label={p.name}
                  value={v}
                  options={p.options.map((o) => ({ value: o, label: o }))}
                  onChange={(x) => void setProp(p.name, x)}
                />
              </Prop>
            )
          if (p.kind === 'boolean')
            return (
              <Prop key={p.name} label={p.name}>
                <Segmented
                  label={p.name}
                  size="sm"
                  stretch
                  value={v === 'false' ? 'false' : 'true'}
                  options={[
                    { value: 'true', label: 'On' },
                    { value: 'false', label: 'Off' },
                  ]}
                  onChange={(x) => void setProp(p.name, x)}
                />
              </Prop>
            )
          if (p.kind === 'number' || p.kind === 'color') {
            const show = (x: string) =>
              node.root &&
              sendToFrame(node.root, { t: 'preview', id: node.id, style: [[cssVar(p.name), dialCss(p, x)]] })
            if (p.kind === 'number')
              return (
                <SliderField
                  key={p.name}
                  label={p.name}
                  value={Number.parseFloat(v) || 0}
                  {...range(p)}
                  onPreview={(x) => show(String(x))}
                  onCommit={(x) => void setProp(p.name, String(x))}
                />
              )
            return (
              <Prop key={p.name} label={p.name}>
                <ColorField label={p.name} value={v} onPreview={show} onCommit={(x) => void setProp(p.name, x)} />
              </Prop>
            )
          }
          if (p.kind === 'text')
            return (
              <TextField
                key={p.name}
                label={p.name}
                value={values.get(p.name) ?? ''}
                onCommit={(x) => void setProp(p.name, x)}
              />
            )
          return (
            <Prop key={p.name} label={p.name}>
              <Choice
                label={p.name}
                value={v || null}
                placeholder="As designed"
                options={all.filter((x) => x.id !== c.id).map((x) => ({ value: x.id, label: x.name }))}
                onChange={(x) => void setProp(p.name, x)}
              />
            </Prop>
          )
        })}
        {c.states.length > 0 && (
          <Prop label="State">
            <Choice
              label="State"
              value={state}
              options={[
                { value: 'default', label: 'Default' },
                ...c.states.map((s) => ({ value: s.state, label: s.state })),
              ]}
              onChange={(x) => void run(project, () => componentsApi.setProps(project, page, node.id, [], x))}
            />
          </Prop>
        )}
        {sub.filter((n) => Boolean(link(n, 'slot'))).length > 0 && (
          <div className="space-y-1">
            <div className="t-label text-ink-3">Slots</div>
            {sub
              .filter((n) => Boolean(link(n, 'slot')))
              .map((s) => (
                <button
                  key={s.id}
                  type="button"
                  onClick={() => useSel.getState().set([s.id])}
                  className="flex h-7 w-full items-center gap-2 rounded-control bg-surface-2 px-2 text-left text-[11.5px] hover:bg-[var(--hover)]"
                >
                  <span className="font-mono text-component">{link(s, 'slot')}</span>
                  <span className="min-w-0 flex-1 truncate text-ink-3">Click to edit slot content</span>
                </button>
              ))}
          </div>
        )}
        <div
          className={cx(
            'flex items-center gap-2 rounded-control px-2 py-1.5 text-[12px]',
            ovCount ? 'bg-component/10 text-ink' : 'text-ink-3',
          )}
          data-overrides={ovCount}
        >
          <span className="min-w-0 flex-1">
            {ovCount
              ? `${ovCount} override${ovCount > 1 ? 's' : ''} (live, not detached)`
              : 'No overrides: matches main'}
          </span>
          {ovCount > 0 && (
            <button
              type="button"
              className="shrink-0 font-medium text-component hover:underline"
              onClick={() => void run(project, () => componentsApi.reset(project, page, node.id))}
            >
              Reset
            </button>
          )}
        </div>
        {ovCount > 0 && (
          <div className="space-y-1.5">
            <Button
              size="sm"
              variant="secondary"
              className="w-full"
              onClick={async () => {
                const updated = await run(project, () => componentsApi.pushOverrides(project, page, node.id))
                if (updated) useDoc.getState().say(`Pushed overrides to main ${c.name}`, 'info')
              }}
            >
              Push overrides to main
            </Button>
            <div className="flex gap-1.5">
              {variantProps.length > 0 && (
                <Button
                  size="sm"
                  className="flex-1"
                  onClick={() => void run(project, () => componentsApi.capture(project, page, node.id, null))}
                >
                  Save as {variantProps.map((p) => values.get(p.name) ?? p.default).join(' · ')}
                </Button>
              )}
              <div className="flex-1">
                <Choice
                  label="Save as state"
                  value={null}
                  placeholder="Save as state…"
                  options={STATES.map((s) => ({
                    value: s,
                    label: s,
                    hint: c.states.some((x) => x.state === s) ? 'adds' : '',
                  }))}
                  onChange={(s) => void run(project, () => componentsApi.capture(project, page, node.id, s))}
                />
              </div>
            </div>
          </div>
        )}
        <Prop label="Component">
          <Choice
            label="Swap component"
            value={c.id}
            options={all.map((x) => ({ value: x.id, label: x.name }))}
            onChange={(x) => x !== c.id && void run(project, () => componentsApi.swap(project, page, node.id, x))}
          />
        </Prop>
        <div className="flex gap-1.5">
          {c.behaviour && (
            <Button
              size="sm"
              variant={live ? 'accent' : 'secondary'}
              icon={I.play}
              aria-pressed={live}
              className="flex-1"
              onClick={() => setLive(live ? null : (node.root ?? null))}
            >
              {live ? 'Live: click to stop' : 'Try it live'}
            </Button>
          )}
          <Button
            size="sm"
            variant="ghost"
            icon={I.detach}
            className={c.behaviour ? '' : 'flex-1'}
            onClick={() => void run(project, () => componentsApi.detach(project, page, node.id))}
          >
            Detach
          </Button>
        </div>
      </div>
    </Section>
  )
}

const VOID = new Set(['img', 'input', 'br', 'hr', 'video', 'audio', 'iframe', 'canvas', 'textarea', 'select'])

/** Where a new instance goes when `id` is the target: inside it if it holds layers, else its parent. */
function holderFor(id: string | null | undefined): string | null {
  const { nodes } = useDoc.getState()
  let n = id ? nodes.get(id) : undefined
  while (n) {
    const canHold = (n.kind === 'el' || n.kind === 'frame') && !VOID.has(n.tag)
    // Instances only take content in their slots.
    let inside: NodeData | undefined = n
    let blocked = false
    while (inside) {
      if (link(inside, 'slot')) break
      if (link(inside, 'instance')) {
        blocked = true
        break
      }
      inside = inside.parent ? nodes.get(inside.parent) : undefined
    }
    if (canHold && !blocked) return n.id
    n = n.parent ? nodes.get(n.parent) : undefined
  }
  return null
}

/** Places an instance of `cid` in `target` (or the selection), selects it. */
export async function placeComponent(cid: string, target?: string | null) {
  const { project, pageId } = useDoc.getState()
  if (!project || !pageId) return
  const parent = holderFor(target ?? useSel.getState().ids[0])
  if (!parent) {
    toast('Select a frame or a layer to place the component in.')
    return
  }
  const id = await run(project.id, () => componentsApi.createInstance(project.id, pageId, parent, cid, null, []))
  if (id) useSel.getState().set([id])
}
