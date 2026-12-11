// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Material (D-165): None, Frosted, Liquid glass, Tinted, Grain or Shader, from a preset (a
 * Material token) with the layer's own settings over it. Writes `set_material`.
 */

import { useEffect, useRef, useState } from 'react'
import { rootOf } from '../canvas/selection'
import { KIND_DEFAULTS, MATERIAL_KINDS, MATERIAL_PRESETS, presetValue, resolveMaterial } from '../design/materials'
import { compileCustom } from '../design/shaders'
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
                  { value: 'warp', label: 'Liquid warp' },
                  { value: 'waves', label: 'Waves' },
                  { value: 'metal', label: 'Brushed metal' },
                  { value: 'grain', label: 'Film grain' },
                  { value: 'halftone', label: 'Halftone' },
                  { value: 'dither', label: 'Dither' },
                  { value: 'custom', label: 'Custom GLSL' },
                ]}
                onChange={(v) => write(v === 'custom' ? { shader: v, glsl: m.glsl ?? STARTER } : { shader: v })}
              />
            </Prop>
            {m.shader === 'custom' && (
              <GlslField key={m.glsl ?? ''} value={m.glsl ?? STARTER} onCommit={(glsl) => write({ glsl })} />
            )}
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

/** What "Custom GLSL" starts from: the names a shader gets, in a small working example. */
const STARTER = `// uv: 0 to 1 across the layer; res: its size in px; t: seconds; c0 to c3: the colours.
void main() {
  vec2 p = (uv - 0.5) * vec2(res.x / res.y, 1.0);
  float r = length(p) + 0.06 * sin(t * 0.8 + p.x * 6.0);
  vec3 col = mix(c0, c1, smoothstep(0.0, 0.75, r));
  o = vec4(mix(col, c2, smoothstep(0.55, 0.95, r) * 0.5), 1.0);
}`

/**
 * The GLSL of a custom shader: compiled as the layer runs it before it is written, so a broken
 * shader never reaches the canvas; the error names its line. Ctrl Enter or leaving the box applies.
 */
function GlslField({ value, onCommit }: { value: string; onCommit: (glsl: string) => void }) {
  const [draft, setDraft] = useState(value)
  const [error, setError] = useState<string | null>(null)
  const ref = useRef<HTMLTextAreaElement>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when the text changes
  useEffect(() => {
    const el = ref.current
    if (!el) return
    el.style.height = 'auto'
    el.style.height = `${Math.min(360, el.scrollHeight + 2)}px`
  }, [draft])
  const apply = () => {
    if (draft === value) return setError(null)
    const r = compileCustom(draft)
    if (!r.ok) return setError(r.line ? `Line ${r.line}: ${r.message}` : r.message)
    setError(null)
    onCommit(draft)
  }
  return (
    <div className="space-y-1">
      <textarea
        ref={ref}
        aria-label="GLSL"
        spellCheck={false}
        rows={6}
        className="t-mono block w-full resize-none rounded-control bg-surface-2 px-2 py-1.5 font-mono text-[11px] text-ink leading-[16px] shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus:shadow-[inset_0_0_0_1px_var(--selection)]"
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={apply}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
            e.preventDefault()
            apply()
          }
          if (e.key === 'Escape') {
            setDraft(value)
            setError(null)
          }
        }}
      />
      <p className={`text-[11px] ${error ? 'text-danger' : 'text-ink-3'}`} role={error ? 'alert' : undefined}>
        {error ?? 'Ctrl Enter applies. Shadertoy mainImage and ShaderPad u_time work too.'}
      </p>
    </div>
  )
}
