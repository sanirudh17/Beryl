// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Versions of one element (D-263): under the selected layer, its name among the others, arrows to
 * flip through them in place, and Keep. Nothing for a layer that has no versions.
 */

import { useEffect, useState } from 'react'
import { commands } from '../bindings'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, IconButton } from '../ui/kit'
import { useLive } from './live'
import { useMeasure } from './measure'
import { useSel, worldRect } from './selection'

const said = (e: unknown) => useDoc.getState().say(String(e), 'error')

/** A copy of the selected layer as a new version of it, shown and selected. */
export async function addVersion() {
  const { project, pageId } = useDoc.getState()
  const id = useSel.getState().ids[0]
  if (!project || !pageId || !id) return
  try {
    const all = await commands.versionAdd(project.id, pageId, id)
    const now = all.find((v) => v.shown)
    if (now) pickSoon(now.id)
  } catch (e) {
    said(e)
  }
}

/** Selects a layer once its patch is here. */
function pickSoon(id: string, tries = 20) {
  if (useDoc.getState().nodes.has(id)) useSel.getState().set([id])
  else if (tries) setTimeout(() => pickSoon(id, tries - 1), 50)
}

const versionOf = (n: { link?: [string, string][] } | undefined) => n?.link?.find(([k]) => k === 'version')?.[1]

export function VersionBar() {
  const id = useSel((s) => (s.ids.length === 1 ? s.ids[0] : undefined))
  const editing = useSel((s) => s.editing)
  const nodes = useDoc((s) => s.nodes)
  const children = useDoc((s) => s.children)
  const { zoom, panX, panY, tool } = useUi()
  const still = useLive((s) => s.boxes.size === 0 && s.scale === null)
  useMeasure((s) => s.v)
  const [sure, setSure] = useState(false)
  // biome-ignore lint/correctness/useExhaustiveDependencies: another layer starts over
  useEffect(() => setSure(false), [id])
  const n = id ? nodes.get(id) : undefined
  const mine = versionOf(n)
  if (!inTauri || !id || !n || !mine || editing || !still || (tool !== 'move' && tool !== 'design')) return null
  const group = mine.split('.')[0]
  const all = (children.get(n.parent ?? '') ?? [])
    .map((k) => ({ id: k, v: versionOf(nodes.get(k)) }))
    .filter((k) => k.v?.split('.')[0] === group)
    .sort((a, b) => Number(a.v?.split('.')[1]) - Number(b.v?.split('.')[1]))
  const at = all.findIndex((v) => v.id === id)
  const r = worldRect(all.find((v) => !nodes.get(v.id)?.hidden)?.id ?? id)
  if (all.length < 2 || !r) return null
  const { project, pageId } = useDoc.getState()
  if (!project || !pageId) return null
  const flip = async (d: number) => {
    const next = all[(at + d + all.length) % all.length]
    if (!next) return
    await commands.versionShow(project.id, pageId, next.id, false).catch(said)
    useSel.getState().set([next.id])
  }
  const keep = () => commands.versionShow(project.id, pageId, id, true).catch(said)
  return (
    <div
      role="toolbar"
      aria-label="Versions"
      data-version-bar
      onPointerDown={(e) => e.stopPropagation()}
      className="island pointer-events-auto absolute flex h-8 max-w-[320px] items-center gap-0.5 px-1 text-[12px]"
      style={{ left: panX + r.x * zoom, top: Math.max(8, panY + (r.y + r.h) * zoom + 30) }}
    >
      <IconButton
        icon={I.chevronLeft}
        label="Previous version"
        iconSize={13}
        className="size-6"
        onClick={() => void flip(-1)}
      />
      <span className="min-w-0 truncate px-1 text-ink">{n.name || `Version ${at + 1}`}</span>
      <span className="shrink-0 pr-1 tabular-nums text-ink-3">
        {at + 1} of {all.length}
      </span>
      <IconButton
        icon={I.chevronRight}
        label="Next version"
        iconSize={13}
        className="size-6"
        onClick={() => void flip(1)}
      />
      {sure ? (
        <Button size="sm" variant="ghost" onClick={() => void keep()}>
          Delete the other {all.length - 1}
        </Button>
      ) : (
        <Button size="sm" variant="ghost" onClick={() => setSure(true)}>
          Keep this
        </Button>
      )}
    </div>
  )
}
