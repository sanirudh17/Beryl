// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The drawing tools. By default a pill at the bottom of the canvas (D-194); the Tools setting can
 * put them back in the slim vertical rail beside the left island. The selected tool is a tile that
 * slides between tools, like the segmented controls' thumb (D-122).
 */

import { useRef } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { TOOLS, type Tool, useUi } from '../state/ui'
import { I, type IconType } from '../ui/icons'
import { cx, IconButton, useThumb } from '../ui/kit'

const ICONS: Record<Tool, IconType> = {
  move: I.move,
  scale: I.expand,
  hand: I.hand,
  frame: I.frame,
  rect: I.rect,
  ellipse: I.ellipse,
  pen: I.pen,
  text: I.text,
  comment: I.comment,
  design: I.design,
}

/** Groups: navigate · draw · annotate. */
const GROUPS: Tool[][] = [
  ['move', 'hand'],
  ['frame', 'rect', 'ellipse', 'pen', 'text'],
  ['comment', 'design'],
]

export function ToolRail({ orientation = 'vertical' }: { orientation?: 'vertical' | 'horizontal' }) {
  const { tool, setTool } = useUi(useShallow((s) => ({ tool: s.tool, setTool: s.setTool })))
  const rail = useRef<HTMLDivElement>(null)
  const thumb = useThumb(rail, '[aria-pressed="true"]', `${tool}:${orientation}`)
  const across = orientation === 'horizontal'
  return (
    <div
      ref={rail}
      role="toolbar"
      aria-label="Tools"
      aria-orientation={orientation}
      data-docked
      className={cx(
        'island tool-rail relative flex items-center',
        across ? 'tool-pill h-10 flex-row px-1' : 'w-12 flex-col self-start p-1.5',
      )}
    >
      {thumb && (
        <span
          aria-hidden
          className="tool-thumb pointer-events-none absolute top-0 left-0 rounded-control"
          data-still={!thumb.slide || undefined}
          style={{ width: thumb.w, height: thumb.h, transform: `translate(${thumb.x}px, ${thumb.y}px)` }}
        />
      )}
      {GROUPS.map((group, i) => (
        <div key={group.join()} className={cx('flex items-center', across ? 'flex-row gap-0.5' : 'flex-col gap-1')}>
          {i > 0 && (
            <div aria-hidden className={across ? 'mx-1.5 h-5 w-px bg-hairline' : 'my-1.5 h-px w-6 bg-hairline'} />
          )}
          {group.map((own) => {
            // Scale (K) works on the selection like Move does, and takes its place while it is on.
            const id = own === 'move' && tool === 'scale' ? 'scale' : own
            const t = TOOLS.find((x) => x.id === id)
            if (!t) return null
            return (
              <IconButton
                key={own}
                icon={ICONS[id]}
                iconSize={across ? 17 : 18}
                label={t.label}
                keys={t.key}
                tipSide={across ? 'top' : 'right'}
                tone="fill"
                active={tool === id}
                onClick={() => setTool(own)}
                className={cx('relative z-[1]', across ? 'size-8' : 'size-9')}
              />
            )
          })}
        </div>
      ))}
    </div>
  )
}
