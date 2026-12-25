// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Motion in the inspector (D-160): pick a motion, its duration, easing, delay and repeat; written
 * as one `animation` declaration. Selecting a frame plays it (still frames hold otherwise).
 */

import { type Animation, animationValue, defaultRepeat, parseAnimation, type Repeat } from '../design/motion'
import { useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { toggleTimeline } from '../motion/Timeline'
import { I } from '../ui/icons'
import { IconButton, Segmented } from '../ui/kit'
import { Choice, NumField, Prop, Row, Section } from './fields'

const EASES = [
  { value: 'ease-out', label: 'Ease out' },
  { value: 'ease-in-out', label: 'Ease in and out' },
  { value: 'ease', label: 'Ease' },
  { value: 'linear', label: 'Linear' },
  { value: 'cubic-bezier(.2,.8,.2,1)', label: 'Snappy' },
  { value: 'cubic-bezier(.34,1.56,.64,1)', label: 'Overshoot' },
]

export function MotionSection({
  declared,
  onCommit,
}: {
  declared: string | undefined
  onCommit: (value: string | null) => void
}) {
  const project = useDoc((s) => s.project?.id)
  const system = useSystem(project)
  const names = system.motions.map((m) => m.name)
  const a = parseAnimation(declared, names)
  const write = (next: Animation | null) => onCommit(next ? animationValue(next) : null)
  const eases = [
    ...EASES,
    ...system.tokens
      .filter((t) => /(^|-)ease($|-)/.test(t.name))
      .map((t) => ({ value: `var(--${t.name})`, label: t.name })),
  ]
  if (a && !eases.some((e) => e.value === a.easing)) eases.push({ value: a.easing, label: a.easing })
  return (
    <Section
      title="Motion"
      action={
        <IconButton icon={I.timeline} label="Timeline" keys="Shift T" className="size-7" onClick={toggleTimeline} />
      }
    >
      <Prop label="Motion">
        <Choice
          label="Motion"
          value={a?.name ?? 'none'}
          options={[
            { value: 'none', label: 'None' },
            ...system.motions.map((m) => ({ value: m.name, label: m.name, hint: m.builtin ? undefined : 'project' })),
          ]}
          onChange={(name) => {
            if (name === 'none') return write(null)
            const m = system.motions.find((x) => x.name === name)
            const repeat = a?.name ? a.repeat : defaultRepeat(m)
            write({
              name,
              duration: a?.duration ?? (repeat === 'once' ? 420 : 1600),
              delay: a?.delay ?? 0,
              easing: a?.easing ?? (repeat === 'once' ? 'ease-out' : 'ease-in-out'),
              repeat,
            })
          }}
        />
      </Prop>
      {a && (
        <>
          <Row>
            <NumField
              label="Duration"
              unit="ms"
              min={0}
              step={20}
              value={`${a.duration}ms`}
              onCommit={(v) =>
                v && write({ ...a, duration: Number.parseFloat(v) * (v.endsWith('s') && !v.endsWith('ms') ? 1000 : 1) })
              }
            />
            <NumField
              label="Delay"
              unit="ms"
              min={0}
              step={20}
              value={`${a.delay}ms`}
              onCommit={(v) =>
                write({ ...a, delay: v ? Number.parseFloat(v) * (v.endsWith('s') && !v.endsWith('ms') ? 1000 : 1) : 0 })
              }
            />
          </Row>
          <Prop label="Easing">
            <Choice label="Easing" value={a.easing} options={eases} onChange={(easing) => write({ ...a, easing })} />
          </Prop>
          <Segmented
            label="Repeat"
            size="sm"
            stretch
            value={a.repeat}
            onChange={(repeat: Repeat) => write({ ...a, repeat })}
            options={[
              { value: 'once', label: 'Once' },
              { value: 'loop', label: 'Loop' },
              { value: 'alternate', label: 'Back and forth' },
            ]}
          />
        </>
      )}
    </Section>
  )
}
