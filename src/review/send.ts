// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Comments direct agents (D-166). What a comment points at is captured when it is written (the
 * layer's path, a style summary, its text, a crop); sending starts a turn scoped to its anchor;
 * the turn's checkpoints become the comment's, so Accept and Revert act on its changes only.
 */

import { type ImageAttachment, type Outgoing, onTurnEnd, useAgentSession } from '../agents/session'
import { commands as rust } from '../bindings'
import { renderFrame } from '../canvas/render'
import { useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { effortFor, protocolFor, useAgents } from '../shell/agents'
import { inTauri } from '../state/settings'
import { describeMarks, type Mark, marksOf, paintMarks } from './marks'
import { type Comment, useReview } from './store'
import { agentName, useTarget } from './target'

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

/** The anchor's box grown to take in its marks, in frame coordinates. */
function areaOf(c: Pick<Comment, 'anchor'>, marks: Mark[]) {
  const b = anchorBox(c)
  let [x0, y0, x1, y1] = [b.x, b.y, b.x + b.w, b.y + b.h]
  for (const m of marks) {
    for (const [x, y] of m.points) {
      x0 = Math.min(x0, x - m.width)
      y0 = Math.min(y0, y - m.width)
      x1 = Math.max(x1, x + m.width)
      y1 = Math.max(y1, y + m.width)
    }
    if (m.tool === 'text') {
      const lines = (m.text ?? '').split('\n')
      x1 = Math.max(x1, (m.points[0]?.[0] ?? 0) + Math.max(...lines.map((l) => l.length)) * m.width * 0.56)
      y1 = Math.max(y1, (m.points[0]?.[1] ?? 0) + lines.length * m.width * 1.25)
    }
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/**
 * A crop of the anchor (with some room around it) as a data URL; null in the preview. With
 * marks, they are drawn in and the crop is a PNG at up to 640 px, so the agent sees the area the
 * way the user marked it (D-220).
 */
export async function cropOf(
  c: Pick<Comment, 'anchor'> & { marks?: Comment['marks'] | Mark[] },
): Promise<string | null> {
  if (!inTauri) return null
  try {
    const marks = marksOf(c as { marks?: Comment['marks'] })
    const blob = await renderFrame(c.anchor.frame, marks.length ? 2 : 1)
    const img = await createImageBitmap(blob)
    const k = marks.length ? 2 : 1
    const b = marks.length ? areaOf(c, marks) : anchorBox(c)
    const pad = marks.length ? 32 : 48
    const w = Math.max(b.w, 160) + pad * 2
    const h = Math.max(b.h, 120) + pad * 2
    const x = Math.max(0, b.x + b.w / 2 - w / 2)
    const y = Math.max(0, b.y + b.h / 2 - h / 2)
    const s = Math.min(1, (marks.length ? 640 : 480) / Math.max(w, h))
    const canvas = document.createElement('canvas')
    canvas.width = Math.round(w * s)
    canvas.height = Math.round(h * s)
    const g = canvas.getContext('2d')
    if (!g) return null
    g.drawImage(img, x * k, y * k, w * k, h * k, 0, 0, canvas.width, canvas.height)
    if (!marks.length) return canvas.toDataURL('image/jpeg', 0.85)
    paintMarks(g, marks, (mx, my) => ({ x: (mx - x) * s, y: (my - y) * s }), s)
    return canvas.toDataURL('image/png')
  } catch {
    return null
  }
}

/**
 * What the agent sees with a comment: its area as rendered now, with the user's marks drawn in,
 * so a circled button or an arrow reads the way the user meant it without a tool call. At most
 * four per turn.
 */
async function picturesOf(list: Comment[]): Promise<ImageAttachment[]> {
  const out: ImageAttachment[] = []
  for (const c of list.slice(0, 4)) {
    const url = await cropOf(c)
    const m = url?.match(/^data:([^;]+);base64,(.+)$/)
    if (m?.[1] && m[2]) out.push({ id: `crop-${c.id}`, name: `comment-${c.number}.png`, mimeType: m[1], data: m[2] })
  }
  return out
}

/** The installed agents are found when the dock first opens; a comment sent before that finds them itself. */
async function agentsKnown() {
  if (!useAgents.getState().list) await useAgents.getState().load()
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

/** The marks in words (frame pixels, with the layers under them), and where to see them. */
function marksBrief(c: Comment): string {
  const marks = marksOf(c)
  if (!marks.length) return ''
  const { nodes } = useDoc.getState()
  const lines = describeMarks(marks, (id) => {
    const n = nodes.get(id)
    return n ? layerName(n) : null
  })
  return [
    `The user marked the design (frame pixels from the frame's top-left; each mark is part of the instruction):`,
    ...lines,
    `get_comment with id ${c.id} shows the area with the marks drawn in.`,
  ].join('\n')
}

function brief(c: Comment, pictured = false): string {
  const target = c.anchor.node ?? c.anchor.frame
  return [
    `Comment ${c.number} on frame ${c.anchor.frame}${c.anchor.node ? `, layer ${c.anchor.node}` : ''} (comment id ${c.id}):`,
    `“${c.text}”`,
    c.context ?? '',
    pictured
      ? `The attached picture comment-${c.number}.png shows that area as it is now${marksOf(c).length ? ', with the marks drawn in' : ''}.`
      : '',
    c.drawing
      ? `The user drew a ${c.drawing.tool} there (${c.drawing.points.length} points) as part of the instruction.`
      : '',
    marksBrief(c),
    `Claim ${target} first (claim_nodes), change only what this comment points at, then call reply_comment with id ${c.id} saying what you changed.`,
  ]
    .filter(Boolean)
    .join('\n')
}

/**
 * Leaves comments for an agent outside Beryl (D-245): they wait as Queued until it claims them.
 * Returns what to do when that agent is not listening yet.
 */
async function leaveFor(to: string, list: Comment[]) {
  for (const c of list) {
    const now = useReview.getState().comments.find((x) => x.id === c.id) ?? c
    await useReview.getState().put({ ...now, to, status: 'queued', agent: null, thread: null })
  }
  const live = useTarget.getState().clients.some((c) => c.live && (to === 'any' || c.id === to))
  return live ? `Waiting for ${agentName(to)}.` : `Waiting for ${agentName(to)}. Tell it: “Watch my Beryl comments.”`
}

/** Takes comments back from an outside agent; one it is still working on opens again. */
export async function takeBack(c: Comment) {
  await useReview.getState().put({ ...c, to: null, agent: null, status: 'open' })
}

/**
 * Sends comments where the picker says: to an outside agent, or to one in Beryl's chat panel.
 * There `sequential` gives them to one agent in order (one turn), `fanout`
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
  const to = useTarget.getState().to
  // "@codex" in the text names one of Beryl's own.
  if (to !== 'beryl' && !agentId) return leaveFor(to, list)
  await agentsKnown()
  if (!outgoing('', agentId)) return 'Connect an agent to send comments.'
  const page = list[0]?.page
  const groups = mode === 'fanout' ? list.map((c) => [c]) : [list]
  for (const group of groups) {
    const images = await picturesOf(group)
    const has = (c: Comment) => images.some((i) => i.id === `crop-${c.id}`)
    const text =
      group.length === 1
        ? brief(group[0] as Comment, has(group[0] as Comment))
        : `Work through these ${group.length} comments in order:\n\n${group.map((c) => brief(c, has(c))).join('\n\n')}`
    const out = outgoing(text, agentId)
    if (!out) return 'Connect an agent to send comments.'
    for (const c of group) await r.put({ ...c, to: null, status: 'queued', agent: out.agentId })
    const thread = await useAgentSession.getState().runInBackground({
      title:
        group.length === 1 ? `Comment ${group[0]?.number}: ${group[0]?.text.slice(0, 40)}` : `${group.length} comments`,
      role: null,
      page: page ?? undefined,
      out,
      images,
    })
    for (const c of group) {
      const now = useReview.getState().comments.find((x) => x.id === c.id) ?? c
      await useReview.getState().put({ ...now, status: 'working', thread })
    }
  }
  return null
}

/** A follow-up in a comment's thread continues the same agent chat, or goes back to the outside agent. */
export async function followUp(c: Comment, text: string) {
  await useReview.getState().put({
    ...c,
    status: c.to ? (c.status === 'working' ? 'working' : 'queued') : c.thread ? 'working' : c.status,
    replies: [...c.replies, { author: 'user:local', text, at: Date.now() }],
  })
  if (!c.thread) return
  await agentsKnown()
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

/**
 * An outside agent hands a comment back through Rust, which has no renderer for the crop: the
 * window draws the "after" picture once the reply arrives.
 */
const drawing = new Set<string>()
export function hookOutsideReplies() {
  return useReview.subscribe((s, was) => {
    if (s.comments === was.comments) return
    for (const c of s.comments) {
      const key = `${c.id}:${c.after}`
      const before = was.comments.find((x) => x.id === c.id)
      if (!c.to || c.status !== 'review' || !c.after || drawing.has(key)) continue
      if (c.afterCrop && before?.after === c.after) continue
      drawing.add(key)
      void cropOf(c).then((afterCrop) => {
        const now = useReview.getState().comments.find((x) => x.id === c.id)
        if (afterCrop && now?.after === c.after) void useReview.getState().put({ ...now, afterCrop })
      })
    }
  })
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
