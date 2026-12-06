// SPDX-License-Identifier: AGPL-3.0-only
/** The slim vertical tool rail beside the left island. The selected tool is a solid accent tile. */

import { useShallow } from 'zustand/react/shallow'
import { TOOLS, type Tool, useUi } from '../state/ui'
import { I, type IconType } from '../ui/icons'
import { IconButton } from '../ui/kit'

const ICONS: Record<Tool, IconType> = {
  move: I.move,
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

export function ToolRail() {
  const { tool, setTool } = useUi(useShallow((s) => ({ tool: s.tool, setTool: s.setTool })))
  return (
    <div
      role="toolbar"
      aria-label="Tools"
      aria-orientation="vertical"
      data-docked
      className="island flex w-12 flex-col items-center self-start p-1.5"
    >
      {GROUPS.map((group, i) => (
        <div key={group.join()} className="flex flex-col items-center gap-1">
          {i > 0 && <div className="my-1.5 h-px w-6 bg-hairline" />}
          {group.map((id) => {
            const t = TOOLS.find((x) => x.id === id)
            if (!t) return null
            return (
              <IconButton
                key={id}
                icon={ICONS[id]}
                iconSize={18}
                label={t.label}
                keys={t.key}
                tipSide="right"
                tone="fill"
                active={tool === id}
                onClick={() => setTool(id)}
                className="size-9"
              />
            )
          })}
        </div>
      ))}
    </div>
  )
}
