// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Components in the inspector (BUILD §11 Components, step 10; D-158). A main component shows its
 * definition: properties, variants, states, behaviour and code link. An instance shows its
 * properties, state, overrides (reset, or save them as a variant or a state), swap, detach and
 * "Try live". Any other layer offers "Create component" (Ctrl+Alt+K).
 */

import { useState } from 'react'
import { zoomToIds } from '../canvas/commands'
import { useSel } from '../canvas/selection'
import { BEHAVIOURS, link, overrides, STATES } from '../design/componentEngine'
import { type Component, componentsApi } from '../design/components'
import { changeDesign, useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { layerName, type NodeData } from '../doc/types'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Kbd, Segmented } from '../ui/kit'
import { Choice, Prop, Section, TextField } from './fields'

type PropKind = 'variant' | 'boolean' | 'text' | 'swap'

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
  if (host) return null
  return (
    <Section title="Component">
      <Button size="sm" icon={I.component} className="w-full" onClick={() => void createComponentFromSelection()}>
        Create component
        <Kbd className="ml-auto">Ctrl+Alt+K</Kbd>
      </Button>
    </Section>
  )
}

function PartOfInstance({ project, node, root }: { project: string; node: NodeData; root: NodeData }) {
  const page = useDoc((s) => s.pageId)
  const ov = overrides(node)
  return (
    <Section title="Instance layer">
      <p className="text-[12px] leading-[18px] text-ink-3">
        Part of <span className="text-ink">{layerName(root)}</span>.{' '}
        {ov.length
          ? `${ov.length} change${ov.length > 1 ? 's' : ''} kept as overrides.`
          : 'Edits here become overrides.'}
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
              Variants, toggles, text and swaps instances can change, like Figma's.
            </p>
          )}
          {c.props.map((p) => (
            <div
              key={p.name}
              className="group flex h-7 items-center gap-2 rounded-control px-1 hover:bg-[var(--hover)]"
            >
              <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{p.name}</span>
              <span className="t-secondary shrink-0 truncate text-ink-3">
                {p.kind === 'variant' ? p.options.join(' · ') : `${p.kind} · ${p.targets.map(nameOf).join(', ')}`}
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
              onAdd={async (p) => {
                const ok = await put({ props: [...c.props, p] })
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
      <Section title="Code" collapsible count={c.code ? 1 : 0}>
        <div className="space-y-2">
          <p className="text-[12px] leading-[18px] text-ink-3">
            Back it with a component in the linked repo. It renders live once a repo is linked.
          </p>
          <TextField
            label="File"
            value={c.code?.path ?? ''}
            placeholder="src/components/Button.tsx"
            onCommit={(v) =>
              void put({ code: v ? { path: v, export: c.code?.export || c.name.replace(/\W/g, ''), props: [] } : null })
            }
          />
          {c.code && (
            <TextField
              label="Export"
              value={c.code.export}
              onCommit={(v) => v && c.code && void put({ code: { ...c.code, export: v } })}
            />
          )}
        </div>
      </Section>
    </>
  )
}

function AddProp({
  layers,
  onAdd,
  onCancel,
}: {
  layers: NodeData[]
  components: Component[]
  onAdd: (p: Component['props'][number]) => void
  onCancel: () => void
}) {
  const [kind, setKind] = useState<PropKind>('variant')
  const [name, setName] = useState('')
  const [options, setOptions] = useState('')
  const [target, setTarget] = useState<string | null>(null)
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
        submit()
      }}
    >
      <Segmented
        label="Property kind"
        size="sm"
        stretch
        value={kind}
        options={[
          { value: 'variant', label: 'Variant' },
          { value: 'boolean', label: 'Toggle' },
          { value: 'text', label: 'Text' },
          { value: 'swap', label: 'Swap' },
        ]}
        onChange={setKind}
      />
      <input
        aria-label="Property name"
        placeholder={
          kind === 'variant' ? 'Size' : kind === 'boolean' ? 'Show icon' : kind === 'text' ? 'Label' : 'Icon'
        }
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
      <div className="flex justify-end gap-1.5">
        <Button size="sm" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button size="sm" variant="accent" type="submit" disabled={!name.trim()}>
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
        <div
          className={cx(
            'flex items-center gap-2 rounded-control px-2 py-1.5 text-[12px]',
            ovCount ? 'bg-accent-subtle/60 text-ink' : 'text-ink-3',
          )}
          data-overrides={ovCount}
        >
          <span className="min-w-0 flex-1">
            {ovCount ? `${ovCount} override${ovCount > 1 ? 's' : ''}` : 'No overrides: it matches the main'}
          </span>
          {ovCount > 0 && (
            <button
              type="button"
              className="shrink-0 font-medium text-accent hover:underline"
              onClick={() => void run(project, () => componentsApi.reset(project, page, node.id))}
            >
              Reset
            </button>
          )}
        </div>
        {ovCount > 0 && (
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
