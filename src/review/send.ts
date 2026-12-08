// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Comments direct agents (D-166). What a comment points at is captured when it is written (the
 * layer's path, a style summary, its text, a crop); sending starts a turn scoped to its anchor;
 * the turn's checkpoints become the comment's, so Accept and Revert act on its changes only.
 */

import { type Outgoing, onTurnEnd, useAgentSession } from '../agents/session'
import { commands as rust } from '../bindings'
import { renderFrame } from '../canvas/render'
import { useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { effortFor, protocolFor, useAgents } from '../shell/agents'
import { inTauri } from '../state/settings'
import { type Comment, useReview } from './store'

/** Where a comment points, in frame coordinates. */
export function anchorBox(c: Pick<Comment, 'anchor'>): { x: number; y: number; w: number; h: number } {
  return { x: c.anchor.x ?? 0, y: c.anchor.y ?? 0, w: c.anchor.w ?? 0, h: c.anchor.h ?? 0 }
}

/** The layer's path, a short style summary and its text: enough that nobody has to explain. */
export function contextOf(c: Pick<Comment, 'anchor'>): string {
  const { nodes } = useDoc.getState()
  const id = c.anchor.node ?? c.anchor.frame
  const path: string[] = []
  for (let n = nodes.get(id); n; n = n.parent ? nodes.get(n.parent) : undefined) path.unshift(layerName(n))
  const n = nodes.get(id)
  const b = anchorBox(c)
  const style = (n?.style ?? [])
    .filter(([k]) =>
      /^(color|background|background-color|font|font-size|font-weight|padding|gap|width|height|border-radius|display)$/.test(
        k,
      ),
    )
    .map(([k, v]) => `${k}: ${v}`)
    .join('; ')
  const text = (n?.text ?? [])
    .map((r) => r.text)
    .join('')
    .slice(0, 200)
  return [
    `Layer: ${path.join(' › ') || id}${c.anchor.node ? ` (${c.anchor.node})` : ''}`,
    c.anchor.kind !== 'node'
      ? `${c.anchor.kind === 'region' ? 'Region' : 'Point'} in the frame at ${Math.round(b.x)}, ${Math.round(b.y)}${c.anchor.kind === 'region' ? `, ${Math.round(b.w)} × ${Math.round(b.h)}` : ''}`
      : '',
    style ? `Style: ${style}` : '',
    text ? `Text: “${text}”` : '',
  ]
    .filter(Boolean)
    .join('\n')
}

/** A crop of the anchor (with some room around it), as a JPEG data URL; null in the preview. */
export async function cropOf(c: Pick<Comment, 'anchor'>): Promise<string | null> {
  if (!inTauri) return null
  try {
    const blob = await renderFrame(c.anchor.frame, 1)
    const img = await createImageBitmap(blob)
    const b = anchorBox(c)
    const pad = 48
    const w = Math.max(b.w, 160) + pad * 2
    const h = Math.max(b.h, 120) + pad * 2
    const x = Math.max(0, b.x + b.w / 2 - w / 2)
    const y = Math.max(0, b.y + b.h / 2 - h / 2)
    const s = Math.min(1, 480 / Math.max(w, h))
    const canvas = document.createElement('canvas')
    canvas.width = Math.round(w * s)
    canvas.height = Math.round(h * s)
    canvas.getContext('2d')?.drawImage(img, x, y, w, h, 0, 0, canvas.width, canvas.height)
    return canvas.toDataURL('image/jpeg', 0.85)
  } catch {
    return null
  }
}

/** The connected agent the dock would use, as an outgoing message. */
export function outgoing(text: string, agentId?: string | null): Outgoing | null {
  const s = useAgents.getState()
  const installed = (s.list ?? []).filter((a) => a.path)
  const agent = installed.find((a) => a.id === (agentId ?? s.chosen)) ?? installed[0]
  if (!agent) return null
  const models = s.modelsByAgent[agent.id] ?? []
  const model = models.find((m) => m.id === s.chosenModel) ?? models[0]
  return {
    text,
    agentId: agent.id,
    modelId: model?.id ?? null,
    modelLabel: model?.label ?? agent.name,
    effort: effortFor(s, agent.id, model),
    protocol: protocolFor(s, agent.id),
  }
}

function brief(c: Comment): string {
  const target = c.anchor.node ?? c.anchor.frame
  return [
    `Comment ${c.number} on frame ${c.anchor.frame}${c.anchor.node ? `, layer ${c.anchor.node}` : ''} (comment id ${c.id}):`,
    `“${c.text}”`,
    c.context ?? '',
    c.drawing
      ? `The user drew a ${c.drawing.tool} there (${c.drawing.points.length} points) as part of the instruction.`
      : '',
    `Claim ${target} first (claim_nodes), change only what this comment points at, then call reply_comment with id ${c.id} saying what you changed.`,
  ]
    .filter(Boolean)
    .join('\n')
}

/**
 * Sends comments to an agent: `sequential` gives them to one agent in order (one turn), `fanout`
 * gives each its own agent working in parallel, each claiming its anchor.
 */
export async function sendComments(
  ids: string[],
  mode: 'sequential' | 'fanout' = 'sequential',
  agentId?: string | null,
) {
  const r = useReview.getState()
  const list = ids.map((id) => r.comments.find((c) => c.id === id)).filter((c): c is Comment => !!c)
  if (!list.length) return 'Nothing to send.'
  const page = list[0]?.page
  const groups = mode === 'fanout' ? list.map((c) => [c]) : [list]
  for (const group of groups) {
    const text =
      group.length === 1
        ? brief(group[0] as Comment)
        : `Work through these ${group.length} comments in order:\n\n${group.map(brief).join('\n\n')}`
    const out = outgoing(text, agentId)
    if (!out) return 'Connect an agent to send comments.'
    for (const c of group) await r.put({ ...c, status: 'queued', agent: out.agentId })
    const thread = await useAgentSession.getState().runInBackground({
      title:
        group.length === 1 ? `Comment ${group[0]?.number}: ${group[0]?.text.slice(0, 40)}` : `${group.length} comments`,
      role: null,
      page: page ?? undefined,
      out,
    })
    for (const c of group) {
      const now = useReview.getState().comments.find((x) => x.id === c.id) ?? c
      await useReview.getState().put({ ...now, status: 'working', thread })
    }
  }
  return null
}

/** A follow-up in a comment's thread continues the same agent chat. */
export async function followUp(c: Comment, text: string) {
  await useReview.getState().put({
    ...c,
    status: c.thread ? 'working' : c.status,
    replies: [...c.replies, { author: 'user:local', text, at: Date.now() }],
  })
  if (!c.thread) return
  const out = outgoing(`Follow-up on comment ${c.number} (id ${c.id}): ${text}`, c.agent)
  if (out) await useAgentSession.getState().sendTo(c.thread, out)
}

/** Revert: undo this comment's changes only, keeping later edits; the comment opens again. */
export async function revertComment(c: Comment) {
  const project = useReview.getState().project
  if (!project || !c.before || !c.after) return
  if (inTauri) await rust.checkpointRevert(project, c.before, c.after)
  await useReview.getState().put({ ...c, status: 'reopened' })
}

export async function acceptComment(c: Comment) {
  await useReview.getState().put({ ...c, status: 'resolved' })
}

/** When a comment's turn ends: its checkpoints, the agent's reply, and the after crop. */
let hooked = false
export function hookReviewTurns() {
  if (hooked) return
  hooked = true
  onTurnEnd((thread, message) => {
    const r = useReview.getState()
    const mine = r.comments.filter((c) => c.thread === thread.id && (c.status === 'working' || c.status === 'queued'))
    if (!mine.length) return
    void (async () => {
      for (const c of mine) {
        const now = useReview.getState().comments.find((x) => x.id === c.id) ?? c
        const replied = now.replies.some((x) => x.author.startsWith('agent:') && (x.at ?? 0) >= (c.updated ?? 0))
        const text = message.text.trim()
        await useReview.getState().put({
          ...now,
          status: now.status === 'resolved' ? 'resolved' : 'review',
          before: message.card?.before ?? now.before,
          after: message.card?.after ?? now.after,
          afterCrop: (await cropOf(now)) ?? now.afterCrop,
          replies:
            replied || !text
              ? now.replies
              : [...now.replies, { author: `agent:${thread.title}`, text: text.slice(0, 4000), at: Date.now() }],
        })
      }
    })()
  })
}
