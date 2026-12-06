// SPDX-License-Identifier: AGPL-3.0-only
/**
 * One frame on the canvas: a sandboxed iframe (allow-scripts only) running the frame runtime.
 * It gets the frame's nodes once, then only the patches that touch them, and reports layout
 * back to the measurement cache.
 */

import { memo, useEffect, useRef } from 'react'
import { onPatch, useDoc } from '../doc/store'
import { type NodeData, toBox } from '../doc/types'
import { DEFAULT_FONT, faceBytes, familiesIn, fontByFamily } from './fonts'
import { useLive } from './live'
import { useMeasure } from './measure'
import { type FromFrame, frameSrcdoc, type ToFrame } from './runtime'
import { useSel } from './selection'

const windows = new Map<string, Window>()
const SRCDOC = frameSrcdoc()

export function sendToFrame(frame: string, msg: ToFrame) {
  windows.get(frame)?.postMessage(msg, '*')
}

function subtreeNodes(frame: string): NodeData[] {
  const { nodes, children } = useDoc.getState()
  const out: NodeData[] = []
  const walk = (id: string) => {
    const n = nodes.get(id)
    if (!n) return
    out.push(n)
    for (const c of children.get(id) ?? []) walk(c)
  }
  walk(frame)
  return out
}

type RunIn = { text: string; br?: boolean; marks?: Record<string, string> }
const norm = (rs: RunIn[]) => rs.map((r) => ({ text: r.text, br: r.br ?? false, marks: r.marks ?? {} }))
const sameRuns = (a: RunIn[], b: RunIn[]) => JSON.stringify(norm(a)) === JSON.stringify(norm(b))

export const FrameView = memo(function FrameView({ id }: { id: string }) {
  const ref = useRef<HTMLIFrameElement>(null)
  const node = useDoc((s) => s.nodes.get(id))
  const live = useLive((s) => s.boxes.get(id))
  const editingHere = useSel((s) => (s.editing ? useDoc.getState().nodes.get(s.editing)?.root === id : false))

  useEffect(() => {
    const iframe = ref.current
    if (!iframe) return
    const known = new Set<string>()
    const sentFonts = new Set<string>()
    /** Sends the library faces these nodes name (and the default) that the frame lacks. */
    const sendFonts = async (nodes: NodeData[]) => {
      const want = new Set<string>([DEFAULT_FONT])
      for (const n of nodes) {
        for (const [k, val] of n.style)
          if (k === 'font-family' || k === 'font') for (const f of familiesIn(val)) want.add(f)
        for (const r of n.text) {
          const span = r.marks?.span
          if (span) for (const f of familiesIn(span)) want.add(f)
        }
      }
      const faces: { family: string; weight: string; style: string; data: ArrayBuffer }[] = []
      for (const family of want) {
        if (sentFonts.has(family)) continue
        sentFonts.add(family)
        const font = fontByFamily(family)
        if (!font) continue
        for (const face of font.faces)
          faces.push({ family: font.family, weight: face.weight, style: face.style, data: await faceBytes(face.url) })
      }
      if (faces.length) windows.get(id)?.postMessage({ t: 'fonts', faces } satisfies ToFrame, '*')
    }
    const init = () => {
      const w = iframe.contentWindow
      if (!w) return
      windows.set(id, w)
      const nodes = subtreeNodes(id)
      known.clear()
      for (const n of nodes) known.add(n.id)
      sentFonts.clear()
      w.postMessage({ t: 'init', frame: id, nodes } satisfies ToFrame, '*')
      void sendFonts(nodes)
    }
    const onMessage = (e: MessageEvent) => {
      if (e.source !== iframe.contentWindow) return
      const m = e.data as FromFrame
      if (m.t === 'ready') init()
      else if (m.t === 'rects') useMeasure.getState().set(id, m.rects, m.height)
      else if (m.t === 'computed') useMeasure.getState().setComputed(m.id, m.values)
      else if (m.t === 'text') {
        const n = useDoc.getState().nodes.get(m.id)
        if (n && !sameRuns(n.text, m.runs)) {
          const runs = norm(m.runs)
          void useDoc.getState().ops(id, [{ op: 'set_text', id: m.id, runs }])
        }
      } else if (m.t === 'editEnd') {
        if (useSel.getState().editing === m.id) useSel.getState().setEditing(null)
        // Hand the keyboard back to the editor.
        iframe.blur()
        window.focus()
      }
    }
    window.addEventListener('message', onMessage)
    const off = onPatch((p) => {
      const w = windows.get(id)
      if (!w) return
      const put: NodeData[] = []
      const del: string[] = []
      for (const n of p.put) {
        if (n.id === id || n.root === id) {
          put.push(n)
          known.add(n.id)
        } else if (known.has(n.id)) {
          del.push(n.id)
          known.delete(n.id)
        }
      }
      for (const d of p.del) {
        if (known.delete(d)) del.push(d)
      }
      if (put.length || del.length) w.postMessage({ t: 'patch', put, del } satisfies ToFrame, '*')
      if (put.length) void sendFonts(put)
    })
    return () => {
      window.removeEventListener('message', onMessage)
      off()
      windows.delete(id)
      useMeasure.getState().drop(id)
    }
  }, [id])

  // Editing text happens inside the frame: give it focus from the user's own gesture.
  useEffect(() => {
    if (editingHere) ref.current?.focus()
  }, [editingHere])

  if (!node) return null
  const box = live ?? toBox(node.frame)
  return (
    <iframe
      ref={ref}
      title={node.name ?? 'Frame'}
      sandbox="allow-scripts"
      srcDoc={SRCDOC}
      tabIndex={-1}
      className="frame-view absolute block border-0"
      style={{
        left: 0,
        top: 0,
        transform: `translate3d(${box.x}px, ${box.y}px, 0)`,
        width: Math.max(1, box.w),
        height: Math.max(1, box.h),
        pointerEvents: editingHere ? 'auto' : 'none',
        visibility: node.hidden ? 'hidden' : 'visible',
        colorScheme: 'light',
      }}
    />
  )
})
