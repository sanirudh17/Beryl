// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The Prototype tab (D-162): a layer's click goes to another frame (or back) with a transition;
 * a frame plays from here. Stored as the layer's `go`, `go-anim` and `go-ms` links, which agents
 * read and write too.
 */

import { rootOf, useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { usePlayer } from '../shell/Player'
import { I } from '../ui/icons'
import { Button } from '../ui/kit'
import { Choice, NumField, Prop, Section } from './fields'

const TRANSITIONS = [
  { value: 'instant', label: 'Instant' },
  { value: 'dissolve', label: 'Dissolve' },
  { value: 'slide-left', label: 'Slide in from right' },
  { value: 'slide-right', label: 'Slide in from left' },
  { value: 'slide-up', label: 'Slide up' },
  { value: 'slide-down', label: 'Slide down' },
  { value: 'push-left', label: 'Push left' },
  { value: 'push-right', label: 'Push right' },
]

export function PrototypePanel() {
  const ids = useSel((s) => s.ids)
  const nodes = useDoc((s) => s.nodes)
  const children = useDoc((s) => s.children)
  const id = ids.length === 1 ? ids[0] : undefined
  const n = id ? nodes.get(id) : undefined
  const frames = (children.get('') ?? []).map((f) => nodes.get(f)).filter((f) => f?.kind === 'frame')
  if (!id || !n) {
    return (
      <div className="space-y-3 p-4">
        <p className="text-[12px] leading-[18px] text-ink-3">
          Select a layer to send a click to another frame. Play shows the frames full-window with their motion running.
        </p>
        <Button
          size="sm"
          variant="ghost"
          icon={I.play}
          disabled={!frames.length}
          onClick={() => {
            const first = frames[0]
            if (first) usePlayer.getState().play(first.id)
          }}
        >
          Play the first frame
        </Button>
      </div>
    )
  }
  const frame = rootOf(nodes, id)
  const isFrame = n.kind === 'frame' && !n.parent
  const link = new Map(n.link ?? [])
  const write = (l: Record<string, string | null>) =>
    frame && void useDoc.getState().ops(frame, [{ op: 'set_link', ids: [id], link: l }])
  const go = link.get('go') ?? 'none'
  const count = isFrame
    ? [...nodes.values()].filter((x) => x.root === id && (x.link ?? []).some(([k]) => k === 'go')).length
    : 0
  return (
    <div data-prototype-panel>
      {isFrame ? (
        <Section title="Frame">
          <p className="mb-3 text-[12px] leading-[18px] text-ink-3">
            {count
              ? `${count} ${count === 1 ? 'layer leads' : 'layers lead'} somewhere from this frame.`
              : 'No layer in this frame leads anywhere yet.'}
          </p>
          <Button size="sm" variant="accent" icon={I.play} onClick={() => usePlayer.getState().play(id)}>
            Play from here
          </Button>
        </Section>
      ) : (
        <Section title="On click">
          <Prop label="Go to">
            <Choice
              label="Go to"
              value={go}
              options={[
                { value: 'none', label: 'Nothing' },
                { value: 'back', label: 'Back' },
                ...frames
                  .filter((f) => f && f.id !== frame)
                  .map((f) => ({ value: (f as { id: string }).id, label: layerName(f as never) })),
              ]}
              onChange={(v) =>
                write(
                  v === 'none'
                    ? { go: null, 'go-anim': null, 'go-ms': null }
                    : { go: v, 'go-anim': link.get('go-anim') ?? 'dissolve', 'go-ms': link.get('go-ms') ?? '300' },
                )
              }
            />
          </Prop>
          {go !== 'none' && (
            <>
              <Prop label="Transition">
                <Choice
                  label="Transition"
                  value={link.get('go-anim') ?? 'dissolve'}
                  options={TRANSITIONS}
                  onChange={(v) => write({ 'go-anim': v })}
                />
              </Prop>
              <NumField
                label="Duration"
                unit="ms"
                min={0}
                max={5000}
                step={50}
                value={`${link.get('go-ms') ?? 300}ms`}
                onCommit={(v) => write({ 'go-ms': v ? String(Math.round(Number.parseFloat(v))) : null })}
              />
            </>
          )}
          {frame && (
            <Button
              size="sm"
              variant="ghost"
              icon={I.play}
              className="mt-3"
              onClick={() => usePlayer.getState().play(frame)}
            >
              Play this frame
            </Button>
          )}
        </Section>
      )}
    </div>
  )
}
