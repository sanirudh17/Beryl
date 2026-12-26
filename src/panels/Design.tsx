// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The inspector's Design tab for the selection: position and size, layout, appearance and type,
 * then every declaration as written. Fields show the declared value, or the computed one dimmed
 * when nothing is declared. Edits go to the engine as `set_styles` (one op per layer, one batch
 * per frame); scrubs preview in the frame first.
 */

import { useEffect } from 'react'
import { sendToFrame } from '../canvas/FrameView'
import { endGesture, useLive } from '../canvas/live'
import { useMeasure } from '../canvas/measure'
import { rootOf, useSel, worldRect } from '../canvas/selection'
import { declsText, parseDecls } from '../design/responsive'
import { frameBox, useDoc } from '../doc/store'
import { layerName, type NodeData, styleOf } from '../doc/types'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Segmented } from '../ui/kit'
import { ComponentSection } from './ComponentPanel'
import {
  AlignFields,
  BreakpointBar,
  CombineSection,
  Constraints,
  EffectsSection,
  FillField,
  FrameReview,
  Resizing,
  VectorSection,
} from './DesignExtras'
import { FontPicker } from './FontPicker'
import { DeviceRows, FramePresetRow } from './FramePresets'
import { ColorField, NumField, Prop, Row, Section, TextField } from './fields'
import { MaterialSection } from './MaterialSection'
import { MotionSection } from './MotionSection'
import { FrameSystem, TextStyleField } from './System'

const COMPUTED = [
  'display',
  'position',
  'flex-direction',
  'flex-wrap',
  'row-gap',
  'column-gap',
  'align-items',
  'justify-content',
  'padding-top',
  'padding-right',
  'padding-bottom',
  'padding-left',
  'opacity',
  'border-top-left-radius',
  'background-color',
  'color',
  'font-family',
  'font-size',
  'font-weight',
  'line-height',
  'letter-spacing',
  'text-align',
]

/** Sends one set of declarations to every selected layer, batched per frame. With a breakpoint
 * chosen, they go to each layer's `bp-<width>` link instead (D-162). */
async function setStyles(ids: string[], styles: Record<string, string | null>) {
  const doc = useDoc.getState()
  const bp = useUi.getState().breakpoint
  if (bp) {
    const byFrame = new Map<string, { op: 'set_link'; ids: string[]; link: Record<string, string | null> }[]>()
    for (const id of ids) {
      const f = rootOf(doc.nodes, id)
      if (!f) continue
      const decls = parseDecls(new Map(doc.nodes.get(id)?.link ?? []).get(`bp-${bp}`))
      for (const [k, v] of Object.entries(styles)) v === null ? decls.delete(k) : decls.set(k, v)
      const text = declsText(decls)
      byFrame.set(f, [...(byFrame.get(f) ?? []), { op: 'set_link', ids: [id], link: { [`bp-${bp}`]: text || null } }])
    }
    for (const [f, ops] of byFrame) await doc.ops(f, ops)
    return
  }
  const byFrame = new Map<string, string[]>()
  for (const id of ids) {
    const f = rootOf(doc.nodes, id)
    if (f) byFrame.set(f, [...(byFrame.get(f) ?? []), id])
  }
  for (const [f, list] of byFrame) {
    const r = await doc.ops(
      f,
      list.map((id) => ({ op: 'set_styles' as const, id, styles })),
    )
    if (!r) for (const id of list) sendToFrame(f, { t: 'preview', id, style: null })
  }
}

function preview(ids: string[], style: [string, string][]) {
  const { nodes } = useDoc.getState()
  for (const id of ids) {
    const f = rootOf(nodes, id)
    if (f) sendToFrame(f, { t: 'preview', id, style })
  }
}

export function Design() {
  const ids = useSel((s) => s.ids)
  const nodes = useDoc((s) => s.nodes)
  useMeasure((s) => s.v)
  const computedAll = useMeasure((s) => s.computed)
  const version = useDoc((s) => s.version)
  const first = ids[0]
  const n = first ? nodes.get(first) : undefined
  const bp = useUi((s) => s.breakpoint)

  // Ask the frame for the computed style of the first selected layer.
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-read after every document change
  useEffect(() => {
    if (!first) return
    const f = rootOf(useDoc.getState().nodes, first)
    if (f) sendToFrame(f, { t: 'computed', id: first, props: COMPUTED })
  }, [first, version])

  if (!n || !first) return null
  const many = ids.length > 1
  const isTopFrame = n.kind === 'frame' && !n.parent
  // With a breakpoint chosen, its overrides show over the base styles (D-162).
  const declared = { ...styleOf(n), ...Object.fromEntries(bp ? parseDecls(new Map(n.link ?? []).get(`bp-${bp}`)) : []) }
  const computed = computedAll.get(first) ?? {}
  const v = (prop: string, ...computedKeys: string[]) => {
    if (declared[prop] !== undefined) return { value: declared[prop], computed: false }
    for (const k of computedKeys.length ? computedKeys : [prop]) {
      const c = computed[k]
      // Transparent and "normal" read as unset.
      if (c && c !== 'rgba(0, 0, 0, 0)' && c !== 'normal') return { value: c, computed: true }
    }
    return { value: undefined, computed: true }
  }
  const set = (prop: string) => (val: string | null) => void setStyles(ids, { [prop]: val })
  const setMany = (styles: Record<string, string | null>) => void setStyles(ids, styles)
  const prev = (prop: string) => (val: string) => preview(ids, [[prop, val]])
  const locked = ids.some((id) => nodes.get(id)?.locked)
  const isContainer = n.kind === 'el' || n.kind === 'frame'
  const display = v('display').value ?? 'block'
  const flex = display.includes('flex')
  const grid = display.includes('grid')
  const isText = n.kind === 'text' || ids.some((id) => nodes.get(id)?.kind === 'text')

  return (
    <div className={locked ? 'pointer-events-none opacity-60' : undefined}>
      <div className="flex h-12 items-center gap-2 border-t border-hairline px-4">
        <span className="t-label min-w-0 flex-1 truncate text-ink">{many ? `${ids.length} layers` : layerName(n)}</span>
        {!many && (
          <span className="t-secondary shrink-0 text-ink-3">
            {isTopFrame ? 'Frame' : n.tag === '#text' ? 'text' : `<${n.tag}>`}
          </span>
        )}
        {locked && <I.lock size={14} className="text-ink-3" />}
      </div>

      {!isTopFrame && <BreakpointBar frame={rootOf(nodes, first)} />}

      {!many && !isTopFrame && <ComponentSection node={n} />}

      {many && <CombineSection ids={ids} />}
      {!many && n.kind === 'svg' && <VectorSection id={first} />}

      {isTopFrame && !many ? <FrameBoxSection node={n} /> : <SizeSection ids={ids} node={n} declared={declared} />}
      {isTopFrame && !many && <FrameReview id={first} />}
      {!many && !isTopFrame && declared.position === 'absolute' && (
        <Constraints id={first} declared={declared} setMany={(s) => void setStyles(ids, s)} />
      )}

      {isContainer && !many && (
        <Section title="Layout">
          <Prop label="Type">
            <Segmented
              label="Display"
              size="sm"
              stretch
              value={flex ? 'flex' : grid ? 'grid' : 'block'}
              onChange={(d) => set('display')(d === 'block' ? null : d)}
              options={[
                { value: 'block', label: 'Block' },
                { value: 'flex', label: 'Flex' },
                { value: 'grid', label: 'Grid' },
              ]}
            />
          </Prop>
          {flex && (
            <Prop label="Direction">
              <Segmented
                label="Direction"
                size="sm"
                stretch
                value={(v('flex-direction').value ?? 'row').startsWith('column') ? 'column' : 'row'}
                onChange={(d) => set('flex-direction')(d === 'row' ? null : d)}
                options={[
                  { value: 'row', label: 'Row' },
                  { value: 'column', label: 'Column' },
                ]}
              />
            </Prop>
          )}
          {(flex || grid) && (
            <>
              <AlignFields declared={declared} computed={computed} grid={grid} set={set} setMany={setMany} />
              <NumField label="Gap" min={0} {...v('gap', 'row-gap')} onPreview={prev('gap')} onCommit={set('gap')} />
            </>
          )}
          <PaddingFields ids={ids} declared={declared} computed={computed} />
        </Section>
      )}

      <Section title="Appearance">
        <Row>
          <NumField
            label="Opacity"
            unit=""
            step={0.05}
            min={0}
            max={1}
            {...v('opacity')}
            onPreview={prev('opacity')}
            onCommit={set('opacity')}
          />
          <NumField
            label="Radius"
            min={0}
            {...v('border-radius', 'border-top-left-radius')}
            onPreview={prev('border-radius')}
            onCommit={set('border-radius')}
          />
        </Row>
        <FillField
          {...(declared.background !== undefined
            ? { value: declared.background, computed: false }
            : v('background-color'))}
          onCommit={(val, gradient) =>
            void setStyles(
              ids,
              gradient
                ? { background: val, 'background-color': null }
                : declared.background !== undefined || !val
                  ? { background: val }
                  : { 'background-color': val },
            )
          }
        />
        <TextField label="Border" value={declared.border} placeholder="none" onCommit={set('border')} wide />
      </Section>

      <EffectsSection declared={declared} set={set} />
      <MaterialSection ids={ids} />

      {isText && (
        <Section title="Text">
          <TextStyleField value={declared.font} onApply={(s) => void setStyles(ids, s)} />
          <FontPicker value={v('font-family').value} onCommit={set('font-family')} />
          <Row>
            <NumField
              label="Size"
              min={1}
              {...v('font-size')}
              onPreview={prev('font-size')}
              onCommit={set('font-size')}
            />
            <NumField
              label="Weight"
              unit=""
              step={100}
              min={100}
              max={900}
              {...v('font-weight')}
              onPreview={prev('font-weight')}
              onCommit={set('font-weight')}
            />
          </Row>
          <Row>
            <NumField
              label="Line"
              unit=""
              step={0.05}
              {...v('line-height')}
              onPreview={prev('line-height')}
              onCommit={set('line-height')}
            />
            <NumField
              label="Letter"
              unit="em"
              step={0.005}
              {...v('letter-spacing')}
              onPreview={prev('letter-spacing')}
              onCommit={set('letter-spacing')}
            />
          </Row>
          <ColorField label="Color" {...v('color')} onPreview={prev('color')} onCommit={set('color')} />
          <Segmented
            label="Align"
            size="sm"
            stretch
            value={
              v('text-align').value === 'center'
                ? 'center'
                : v('text-align').value === 'right' || v('text-align').value === 'end'
                  ? 'right'
                  : 'left'
            }
            onChange={(a) => set('text-align')(a === 'left' ? null : a)}
            options={[
              { value: 'left', label: 'Left' },
              { value: 'center', label: 'Center' },
              { value: 'right', label: 'Right' },
            ]}
          />
        </Section>
      )}

      {!isTopFrame && <MotionSection declared={declared.animation} onCommit={set('animation')} />}

      {!many && <Declarations ids={ids} node={n} />}
    </div>
  )
}

function FrameBoxSection({ node }: { node: NodeData }) {
  const live = useLive((s) => s.boxes.get(node.id))
  const b = live ?? frameBox(node)
  const commit = (k: 'x' | 'y' | 'w' | 'h') => (val: string | null) => {
    const num = Number.parseFloat(val ?? '')
    if (!Number.isFinite(num)) return
    void useDoc
      .getState()
      .updateFrame(node.id, { ...frameBox(node), [k]: k === 'w' || k === 'h' ? Math.max(1, num) : num })
  }
  const prev = (k: 'x' | 'y' | 'w' | 'h') => (val: string) => {
    const num = Number.parseFloat(val)
    if (!Number.isFinite(num)) return
    const boxes = new Map(useLive.getState().boxes)
    boxes.set(node.id, { ...frameBox(node), [k]: num })
    useLive.getState().set({ boxes })
  }
  const done = (k: 'x' | 'y' | 'w' | 'h') => (val: string | null) => {
    commit(k)(val)
    endGesture()
  }
  return (
    <Section title="Frame">
      <Row>
        <NumField label="X" unit="" value={String(b.x)} onPreview={prev('x')} onCommit={done('x')} />
        <NumField label="Y" unit="" value={String(b.y)} onPreview={prev('y')} onCommit={done('y')} />
      </Row>
      <Row>
        <NumField label="W" unit="" min={1} value={String(b.w)} onPreview={prev('w')} onCommit={done('w')} />
        <NumField label="H" unit="" min={1} value={String(b.h)} onPreview={prev('h')} onCommit={done('h')} />
      </Row>
      <FramePresetRow node={node} />
      <DeviceRows node={node} />
      <FrameSystem node={node} />
    </Section>
  )
}

function SizeSection({ ids, node, declared }: { ids: string[]; node: NodeData; declared: Record<string, string> }) {
  const r = worldRect(node.id)
  const abs = declared.position === 'absolute'
  const set = (prop: string) => (val: string | null) => void setStyles(ids, { [prop]: val })
  const prev = (prop: string) => (val: string) => preview(ids, [[prop, val]])
  const size = (prop: 'width' | 'height', measured?: number) => ({
    value: declared[prop] ?? (measured !== undefined ? `${Math.round(measured * 10) / 10}px` : undefined),
    computed: declared[prop] === undefined,
  })
  return (
    <Section title="Size">
      {abs && (
        <Row>
          <NumField
            label="X"
            value={declared.left}
            placeholder="auto"
            onPreview={prev('left')}
            onCommit={set('left')}
          />
          <NumField label="Y" value={declared.top} placeholder="auto" onPreview={prev('top')} onCommit={set('top')} />
        </Row>
      )}
      <Row>
        <NumField label="W" min={0} {...size('width', r?.w)} onPreview={prev('width')} onCommit={set('width')} />
        <NumField label="H" min={0} {...size('height', r?.h)} onPreview={prev('height')} onCommit={set('height')} />
      </Row>
      {ids.length === 1 && !abs && (
        <Resizing id={node.id} declared={declared} setMany={(s) => void setStyles(ids, s)} />
      )}
    </Section>
  )
}

function PaddingFields({
  ids,
  declared,
  computed,
}: {
  ids: string[]
  declared: Record<string, string>
  computed: Record<string, string>
}) {
  // Read the shorthand (1–4 values) or the longhands, else what the frame computed.
  const parts = (declared.padding ?? '').split(/\s+/).filter(Boolean)
  const [t, r, b, l] =
    parts.length === 1
      ? [parts[0], parts[0], parts[0], parts[0]]
      : parts.length === 2
        ? [parts[0], parts[1], parts[0], parts[1]]
        : parts.length === 3
          ? [parts[0], parts[1], parts[2], parts[1]]
          : [parts[0], parts[1], parts[2], parts[3]]
  const side = (name: 'top' | 'right' | 'bottom' | 'left', fromShorthand: string | undefined) => {
    const own = declared[`padding-${name}`] ?? fromShorthand
    return own !== undefined ? { value: own, computed: false } : { value: computed[`padding-${name}`], computed: true }
  }
  const sides = { top: side('top', t), right: side('right', r), bottom: side('bottom', b), left: side('left', l) }
  /** Writes all four sides back as one shorthand, so the layer keeps a single padding rule. */
  const commit = (name: keyof typeof sides) => (val: string | null) => {
    const next = { ...sides, [name]: { value: val ?? '0px', computed: false } }
    const vals = (['top', 'right', 'bottom', 'left'] as const).map((k) => next[k].value ?? '0px')
    const styles: Record<string, string | null> = {
      padding: vals.join(' '),
      'padding-top': null,
      'padding-right': null,
      'padding-bottom': null,
      'padding-left': null,
    }
    for (const k of Object.keys(styles)) if (k !== 'padding' && declared[k] === undefined) delete styles[k]
    void setStyles(ids, styles)
  }
  const prev = (name: string) => (val: string) => preview(ids, [[`padding-${name}`, val]])
  return (
    <div className="space-y-2">
      <p className="t-secondary text-ink-3">Padding</p>
      <div className="grid grid-cols-4 gap-1.5">
        <NumField
          label="T"
          ariaLabel="Padding top"
          min={0}
          {...sides.top}
          onPreview={prev('top')}
          onCommit={commit('top')}
        />
        <NumField
          label="R"
          ariaLabel="Padding right"
          min={0}
          {...sides.right}
          onPreview={prev('right')}
          onCommit={commit('right')}
        />
        <NumField
          label="B"
          ariaLabel="Padding bottom"
          min={0}
          {...sides.bottom}
          onPreview={prev('bottom')}
          onCommit={commit('bottom')}
        />
        <NumField
          label="L"
          ariaLabel="Padding left"
          min={0}
          {...sides.left}
          onPreview={prev('left')}
          onCommit={commit('left')}
        />
      </div>
    </div>
  )
}

/** Every declaration as written, editable; the place for anything the fields above don't cover. */
function Declarations({ ids, node }: { ids: string[]; node: NodeData }) {
  const set = (prop: string) => (val: string | null) => void setStyles(ids, { [prop]: val })
  return (
    <Section title="Styles" collapsible count={node.style.length}>
      {node.style.length === 0 && <p className="t-secondary text-ink-3">No styles yet.</p>}
      {node.style.map(([k, val]) => (
        <TextField key={k} label={k} value={val} onCommit={set(k)} wide />
      ))}
      <TextField
        label="Add"
        value=""
        placeholder="property: value"
        wide
        onCommit={(line) => {
          const i = line?.indexOf(':') ?? -1
          if (!line || i < 1) return
          void setStyles(ids, {
            [line.slice(0, i).trim()]: line
              .slice(i + 1)
              .trim()
              .replace(/;$/, ''),
          })
        }}
      />
    </Section>
  )
}
