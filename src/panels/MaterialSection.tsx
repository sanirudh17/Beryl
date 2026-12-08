// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Material (D-165): None, Frosted, Liquid glass, Tinted, Grain or Shader, from a preset (a
 * Material token) with the layer's own settings over it. Writes `set_material`.
 */

import { rootOf } from '../canvas/selection'
import { KIND_DEFAULTS, MATERIAL_KINDS, MATERIAL_PRESETS, presetValue, resolveMaterial } from '../design/materials'
import { designApi, useDesign, useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { Button } from '../ui/kit'
import { Choice, ColorField, NumField, Prop, Section, TextField } from './fields'

type Slider = [key: string, label: string, min: number, max: number, unit: string]

const SLIDERS: Record<string, Slider[]> = {
  frosted: [
    ['blur', 'Frost', 0, 60, 'px'],
    ['saturate', 'Saturation', 0, 300, '%'],
    ['tint-amount', 'Tint amount', 0, 100, '%'],
    ['rim', 'Rim', 0, 100, '%'],
    ['shadow', 'Shadow', 0, 100, '%'],
    ['grain', 'Grain', 0, 100, '%'],
  ],
  glass: [
    ['thickness', 'Thickness', 0, 80, 'px'],
    ['bezel', 'Bezel', 0, 80, 'px'],
    ['refraction', 'Refraction', 0, 100, '%'],
    ['blur', 'Frost', 0, 60, 'px'],
    ['dispersion', 'Dispersion', 0, 100, '%'],
    ['saturate', 'Saturation', 0, 300, '%'],
    ['tint-amount', 'Tint amount', 0, 100, '%'],
    ['rim', 'Rim', 0, 100, '%'],
    ['rim-angle', 'Rim angle', 0, 360, '°'],
    ['glow', 'Inner glow', 0, 100, '%'],
    ['shadow', 'Shadow', 0, 100, '%'],
  ],
  tinted: [
    ['tint-amount', 'Tint amount', 0, 100, '%'],
    ['blur', 'Frost', 0, 60, 'px'],
    ['saturate', 'Saturation', 0, 300, '%'],
    ['rim', 'Rim', 0, 100, '%'],
    ['shadow', 'Shadow', 0, 100, '%'],
  ],
  grain: [['grain', 'Grain', 0, 100, '%']],
  shader: [['speed', 'Speed', 0, 100, '%']],
}

export function MaterialSection({ ids }: { ids: string[] }) {
  const nodes = useDoc((s) => s.nodes)
  const project = useDoc((s) => s.project?.id)
  const sys = useSystem(project)
  const first = ids[0] ? nodes.get(ids[0]) : undefined
  if (!first) return null
  const own = Object.fromEntries(first.mat ?? [])
  const m = resolveMaterial(first.mat, sys.tokens)
  const kind = m.kind ?? 'none'
  const frame = rootOf(nodes, first.id)
  const write = (mat: Record<string, string | null>) =>
    frame && void useDoc.getState().ops(frame, [{ op: 'set_material', ids, material: mat }])
  const clearAll = () => Object.fromEntries(Object.keys(own).map((k) => [k, null])) as Record<string, string | null>
  const presets = [
    ...MATERIAL_PRESETS.map((p) => ({ value: p.name, label: p.label })),
    ...sys.tokens.filter((t) => t.kind === 'material').map((t) => ({ value: t.name, label: t.name })),
  ]
  const savePreset = async () => {
    if (!project) return
    const existing = new Set(sys.tokens.map((t) => t.name))
    let n = 1
    while (existing.has(`material-${n}`)) n++
    const name = `material-${n}`
    await designApi.putToken(project, {
      name,
      kind: 'material',
      light: presetValue(m),
      dark: null,
      group: 'materials',
    } as never)
    await useDesign.getState().load(project)
    write({ ...clearAll(), preset: name })
  }
  return (
    // Open by itself when the layer has a material; a title to open otherwise.
    <Section key={kind === 'none' ? 'none' : 'set'} title="Material" collapsible={kind === 'none'}>
      <div data-material-section className="space-y-2">
        <Prop label="Material">
          <Choice
            label="Material"
            value={kind}
            options={MATERIAL_KINDS.map((k) => ({ value: k.value as string, label: k.label }))}
            onChange={(v) => {
              if (v === 'none') return write(clearAll())
              const preset = KIND_DEFAULTS[v]
              write({ ...clearAll(), kind: v, ...(preset ? { preset } : {}) })
            }}
          />
        </Prop>
        {kind !== 'none' && kind !== 'grain' && kind !== 'shader' && (
          <Prop label="Preset">
            <Choice
              label="Preset"
              value={own.preset ?? null}
              placeholder="Custom"
              options={presets}
              onChange={(v) => write({ ...clearAll(), preset: v })}
            />
          </Prop>
        )}
        {kind === 'shader' && (
          <>
            <Prop label="Shader">
              <Choice
                label="Shader"
                value={m.shader ?? 'mesh'}
                options={[
                  { value: 'mesh', label: 'Mesh gradient' },
                  { value: 'aurora', label: 'Aurora' },
                  { value: 'noise', label: 'Noise field' },
                ]}
                onChange={(v) => write({ shader: v })}
              />
            </Prop>
            <TextField
              label="Colours"
              value={m.colors ?? '#7c5cff, #00c2ff, #ff7ab6, #ffd166'}
              onCommit={(v) => write({ colors: v })}
              wide
            />
          </>
        )}
        {(kind === 'frosted' || kind === 'glass' || kind === 'tinted') && (
          <ColorField label="Tint" value={m.tint} onCommit={(v) => write({ tint: v })} />
        )}
        {(SLIDERS[kind] ?? []).map(([k, label, min, max, unit]) => (
          <NumField
            key={k}
            label={label}
            unit={unit === '°' || unit === '%' ? '' : unit}
            min={min}
            max={max}
            value={m[k] != null ? `${m[k]}${unit === 'px' ? 'px' : ''}` : undefined}
            placeholder="0"
            onCommit={(v) => write({ [k]: v == null || v === '' ? null : String(Number.parseFloat(v)) })}
          />
        ))}
        {kind !== 'none' && kind !== 'grain' && (
          <label className="flex items-center gap-2 pt-1 text-[12px] text-ink-2">
            <input
              type="checkbox"
              checked={m.contrast === 'on'}
              onChange={(e) => write({ contrast: e.currentTarget.checked ? 'on' : null })}
            />
            Keep text readable
          </label>
        )}
        {kind !== 'none' && kind !== 'grain' && kind !== 'shader' && (
          <Button size="sm" variant="ghost" onClick={() => void savePreset()}>
            Save as preset
          </Button>
        )}
      </div>
    </Section>
  )
}
