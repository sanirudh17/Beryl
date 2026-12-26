// SPDX-License-Identifier: AGPL-3.0-only
/**
 * One frame on the canvas: a sandboxed iframe (allow-scripts only) running the frame runtime.
 * It gets the frame's nodes once, then only the patches that touch them, and reports layout
 * back to the measurement cache.
 */

import { memo, useEffect, useRef, useState } from 'react'
import { agentMade, frameBuilding } from '../agents/presence'
import { commands } from '../bindings'
import { materialsFor, type PlayingShader, playingShaders } from '../design/materials'
import { renderShaderBitmap } from '../design/shaders'
import { useDesign, usedTokenFamilies } from '../design/system'
import { onPatch, useDoc } from '../doc/store'
import { type NodeData, toBox } from '../doc/types'
import { frameAtLaunch } from '../shell/launch'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { covered, inView } from './budget'
import { viewport } from './commands'
import { setSolid, useCover } from './cover'
import { deviceFor, deviceId } from './devices'
import { DEFAULT_FONT, faceBytes, familiesIn, fontByFamily, useProjectFonts } from './fonts'
import { useLive } from './live'
import { useMeasure } from './measure'
import { type FromFrame, frameSrcdoc, type ToFrame } from './runtime'
import { useSel } from './selection'
import { TextCache } from './textCache'

const windows = new Map<string, Window>()
/** One window-level message router instead of N listeners (52+ iframes checked e.source on every message). */
const frameHandlers = new Map<Window, (m: FromFrame) => void>()
const pendingFrames = new Set<{ iframe: HTMLIFrameElement; fn: (m: FromFrame) => void }>()
let routerInstalled = false

function ensureMessageRouter() {
  if (routerInstalled || typeof window === 'undefined') return
  routerInstalled = true
  window.addEventListener('message', (e: MessageEvent) => {
    const src = e.source as Window | null
    if (!src) return
    const fn = frameHandlers.get(src)
    if (fn) {
      fn(e.data as FromFrame)
      return
    }
    if (pendingFrames.size) {
      for (const entry of pendingFrames) {
        if (entry.iframe.contentWindow === src) {
          pendingFrames.delete(entry)
          frameHandlers.set(src, entry.fn)
          entry.fn(e.data as FromFrame)
          return
        }
      }
    }
  })
}

const SRCDOC = frameSrcdoc()
/** Pictures as text, for the frames that show them: 64 MB at most. */
const assets = new TextCache(64_000_000)

function fetchAssetData(projectId: string, filename: string): Promise<string | null> {
  return assets.get(`${projectId}/${filename}`, () =>
    inTauri ? commands.projectAssetData(projectId, filename).catch(() => null) : Promise.resolve(null),
  )
}

async function resolveNodeAssets(nodes: NodeData[]): Promise<NodeData[]> {
  const projectId = useDoc.getState().project?.id
  if (!projectId || !inTauri) return nodes
  const needs = nodes.some(
    (n) => n.attrs.some(([, v]) => v.includes('beryl-asset:')) || n.style.some(([, v]) => v.includes('beryl-asset:')),
  )
  if (!needs) return nodes
  const replaceIn = async (val: string): Promise<string> => {
    if (!val.includes('beryl-asset:')) return val
    const matches = [...val.matchAll(/beryl-asset:([A-Za-z0-9._/-]+)/g)]
    let out = val
    for (const m of matches) {
      const dataUrl = await fetchAssetData(projectId, m[1] ?? '')
      if (dataUrl) out = out.replace(m[0], dataUrl)
    }
    return out
  }
  return Promise.all(
    nodes.map(async (n) => {
      const hasAttr = n.attrs.some(([, v]) => v.includes('beryl-asset:'))
      const hasStyle = n.style.some(([, v]) => v.includes('beryl-asset:'))
      if (!hasAttr && !hasStyle) return n
      return {
        ...n,
        attrs: hasAttr
          ? await Promise.all(n.attrs.map(async ([k, v]): Promise<[string, string]> => [k, await replaceIn(v)]))
          : n.attrs,
        style: hasStyle
          ? await Promise.all(n.style.map(async ([k, v]): Promise<[string, string]> => [k, await replaceIn(v)]))
          : n.style,
      }
    }),
  )
}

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

/** Frame windows whose materials include a moving shader (they play while selected or live). */
const animatedMat = new Set<string>()

export const FrameView = memo(function FrameView({
  id,
  mirror,
}: {
  id: string
  mirror?: { w: number; x: number; y: number }
}) {
  // A mirror (D-162) is the same frame at another width, live and read-only beside it.
  const wkey = mirror ? `${id}@${mirror.w}` : id
  const [mirrorH, setMirrorH] = useState(0)
  const ref = useRef<HTMLIFrameElement>(null)
  const [painted, setPainted] = useState(false)
  // The window waits for the frames on screen at launch to paint (shell/launch.ts); one that
  // never paints is covered by the gate's cap.
  const [atLaunch] = useState(() => (mirror ? null : frameAtLaunch(wkey)))
  useEffect(() => {
    if (painted) atLaunch?.()
  }, [painted, atLaunch])
  const node = useDoc((s) => s.nodes.get(id))
  const live = useLive((s) => s.boxes.get(id))
  const editingHere = useSel((s) => (s.editing ? useDoc.getState().nodes.get(s.editing)?.root === id : false))
  const liveHere = useUi((s) => s.liveFrame === id)
  const selectedHere = useSel((s) => s.ids.some((x) => x === id || useDoc.getState().nodes.get(x)?.root === id))

  const isMirror = !!mirror
  useEffect(() => {
    const iframe = ref.current
    if (!iframe) return
    const known = new Set<string>()
    const sentFonts = new Set<string>()
    /** Sends the library faces these nodes name (and the default) that the frame lacks. */
    const sendFonts = async (nodes: NodeData[]) => {
      const want = new Set<string>([DEFAULT_FONT])
      const project = useDoc.getState().project?.id
      if (project) {
        const tokens = useDesign.getState().byProject[project]?.tokens
        if (tokens?.length) for (const f of usedTokenFamilies(nodes, tokens)) want.add(f)
      }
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
      if (faces.length) windows.get(wkey)?.postMessage({ t: 'fonts', faces } satisfies ToFrame, '*')
    }
    /** The project's tokens as custom properties (D-156). */
    let lastTokensCss = ''
    const sendTokens = () => {
      const project = useDoc.getState().project?.id
      const css = project ? (useDesign.getState().byProject[project]?.css ?? '') : ''
      if (css === lastTokensCss) return
      lastTokensCss = css
      windows.get(wkey)?.postMessage({ t: 'tokens', css } satisfies ToFrame, '*')
    }
    /** Materials (D-165): glass filters, frost, grain and shaders, at the layers' measured sizes. */
    let matTimer = 0
    let paintTimer = 0
    let lastMat = ''
    let hasMaterials = false
    const sendMaterials = (t = 0) => {
      if (!lastMat && !hasMaterials) return
      const nodes = subtreeNodes(id)
      hasMaterials = nodes.some((n) => n.mat?.length)
      if (!lastMat && !hasMaterials) return
      const project = useDoc.getState().project?.id
      const tokens = project ? (useDesign.getState().byProject[project]?.tokens ?? []) : []
      const sizes = useMeasure.getState().frames.get(id) ?? new Map()
      void materialsFor(nodes, sizes, tokens, t).then((m) => {
        const key = m.css + m.defs + m.contrast.join()
        if (m.animated) animatedMat.add(wkey)
        else animatedMat.delete(wkey)
        if (key === lastMat) return
        lastMat = key
        windows
          .get(wkey)
          ?.postMessage({ t: 'materials', css: m.css, defs: m.defs, contrast: m.contrast } satisfies ToFrame, '*')
      })
    }
    const scheduleMaterials = () => {
      if (!lastMat && !hasMaterials) return
      clearTimeout(matTimer)
      matTimer = window.setTimeout(() => sendMaterials(), 40)
    }
    const init = () => {
      const w = iframe.contentWindow
      if (!w) return
      windows.set(wkey, w)
      const nodes = subtreeNodes(id)
      known.clear()
      hasMaterials = false
      for (const n of nodes) {
        known.add(n.id)
        if (n.mat?.length) hasMaterials = true
      }
      sentFonts.clear()
      lastTokensCss = ''
      void resolveNodeAssets(nodes).then((resolved) => {
        const enter = agentMade(id)
        windows.get(wkey)?.postMessage({ t: 'init', frame: id, nodes: resolved, enter } satisfies ToFrame, '*')
      })
      void sendFonts(nodes)
      sendTokens()
      lastMat = ''
      scheduleMaterials()
      // Shown when it first reports its layout; this only guards a frame that never does.
      clearTimeout(paintTimer)
      paintTimer = window.setTimeout(() => setPainted(true), 600)
    }
    const onFrameMessage = (m: FromFrame) => {
      if (m.t === 'ready') init()
      else if (m.t === 'rects') {
        clearTimeout(paintTimer)
        if (isMirror) setMirrorH(m.height)
        else {
          useMeasure.getState().set(id, m.rects, m.height)
          setSolid(id, m.solid)
        }
        setPainted(true)
      } else if (isMirror) return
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
    ensureMessageRouter()
    // Register without reading `iframe.contentWindow` eagerly (touching it during mount forces
    // synchronous iframe window creation); the router promotes this entry to O(1) on `ready`.
    const pendingEntry = { iframe, fn: onFrameMessage }
    pendingFrames.add(pendingEntry)
    const off = onPatch((p) => {
      const w = windows.get(wkey)
      if (!w) return
      const put: NodeData[] = []
      const del: string[] = []
      for (const n of p.put) {
        if (n.id === id || n.root === id) {
          put.push(n)
          known.add(n.id)
          if (n.mat?.length) hasMaterials = true
        } else if (known.has(n.id)) {
          del.push(n.id)
          known.delete(n.id)
        }
      }
      for (const d of p.del) {
        if (known.delete(d)) del.push(d)
      }
      if (put.length || del.length) {
        // An agent's change crossfades in; your own lands at once.
        const smooth = useDoc.getState().pending === 0 && frameBuilding(id)
        void resolveNodeAssets(put).then((resolved) => {
          windows.get(wkey)?.postMessage({ t: 'patch', put: resolved, del, smooth } satisfies ToFrame, '*')
        })
      }
      if (put.length) void sendFonts(put)
      if (put.length || del.length) scheduleMaterials()
    })
    const offMeasure = useMeasure.subscribe((st, prev) => {
      if ((hasMaterials || lastMat) && st.frames.get(id) !== prev.frames.get(id)) scheduleMaterials()
    })
    const offFonts = useProjectFonts.subscribe(() => {
      void sendFonts(subtreeNodes(id))
    })
    const offTokens = useDesign.subscribe((s, prev) => {
      const project = useDoc.getState().project?.id
      if (project && s.byProject[project] !== prev.byProject[project]) {
        sendTokens()
        void sendFonts(subtreeNodes(id))
        scheduleMaterials()
      }
    })
    return () => {
      pendingFrames.delete(pendingEntry)
      const storedWin = windows.get(wkey)
      if (storedWin && frameHandlers.get(storedWin) === onFrameMessage) frameHandlers.delete(storedWin)
      off()
      offFonts()
      offTokens()
      offMeasure()
      clearTimeout(matTimer)
      clearTimeout(paintTimer)
      windows.delete(wkey)
      if (!isMirror) {
        useMeasure.getState().drop(id)
        setSolid(id, false)
      }
    }
  }, [id, wkey, isMirror])

  // Shader layers move while the frame plays (selected or live), at up to 30 fps: each moving layer
  // is drawn to an ImageBitmap and handed to the frame, which shows it on a canvas behind the
  // layer (D-203). The still picture in the materials CSS stays underneath for when play stops.
  useEffect(() => {
    if (!(selectedHere || liveHere)) return
    const start = performance.now()
    let raf = 0
    let last = 0
    let layers: PlayingShader[] = []
    let layersAt = -1
    const tick = (now: number) => {
      raf = requestAnimationFrame(tick)
      if (now - last < 32 || !animatedMat.has(wkey) || document.hidden) return
      last = now
      // The layer list follows edits, at most twice a second.
      if (now - layersAt > 500) {
        layersAt = now
        const project = useDoc.getState().project?.id
        const tokens = project ? (useDesign.getState().byProject[project]?.tokens ?? []) : []
        layers = playingShaders(subtreeNodes(id), useMeasure.getState().frames.get(id) ?? new Map(), tokens)
      }
      const t = (now - start) / 1000
      const frames: { id: string; bitmap: ImageBitmap }[] = []
      for (const L of layers) {
        const bitmap = renderShaderBitmap(L.kind, L.colors, L.w, L.h, L.at(t), L.glsl)
        if (bitmap) frames.push({ id: L.id, bitmap })
      }
      if (frames.length)
        windows.get(wkey)?.postMessage(
          { t: 'shaderFrame', frames } satisfies ToFrame,
          '*',
          frames.map((f) => f.bitmap),
        )
    }
    raf = requestAnimationFrame(tick)
    return () => {
      cancelAnimationFrame(raf)
      windows.get(wkey)?.postMessage({ t: 'shaderFrame', frames: [], stop: true } satisfies ToFrame, '*')
    }
  }, [selectedHere, liveHere, wkey, id])

  // Editing text happens inside the frame: give it focus from the user's own gesture.
  useEffect(() => {
    if (editingHere && !isMirror) ref.current?.focus()
  }, [editingHere, isMirror])

  // Working controls respond only in the live frame (D-158).
  useEffect(() => {
    windows.get(wkey)?.postMessage({ t: 'live', on: liveHere } satisfies ToFrame, '*')
    if (liveHere && !isMirror) ref.current?.focus()
  }, [wkey, liveHere, isMirror])

  useEffect(() => {
    windows.get(wkey)?.postMessage({ t: 'play', on: selectedHere || liveHere } satisfies ToFrame, '*')
  }, [wkey, selectedHere, liveHere])

  const own = live ?? toBox(node?.frame)
  const box = mirror ? { x: mirror.x, y: mirror.y, w: mirror.w, h: Math.max(mirrorH, 200) } : own
  // Off screen, or behind a solid frame, it keeps its document but paints nothing (D-256, D-284).
  const over = useCover((s) => (isMirror ? undefined : s.over.get(id)))
  const seen = useUi((s) => inView(box, s, viewport) && (editingHere || liveHere || !covered(box, over, s, viewport)))
  if (!node) return null
  const device = mirror ? null : deviceId(node)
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
        pointerEvents: !mirror && (editingHere || liveHere) ? 'auto' : 'none',
        visibility: node.hidden || !seen ? 'hidden' : 'visible',
        // A frame shows once it has drawn its content, never as a blank white box first.
        opacity: painted ? 1 : 0,
        transition: 'opacity 120ms ease-out',
        borderRadius: device ? deviceFor(device, box.w, box.h).radius : undefined,
        colorScheme: 'light',
      }}
    />
  )
})

/** "Show at every screen" (D-162): a frame with `mirrors` on shows live copies at each other
 * screen width to its right. They are views, not layers: nothing is copied into the document.
 * Frames with mirrors off do not subscribe to zoom or screens. */
export const Mirrors = memo(function Mirrors({ id }: { id: string }) {
  const on = useDoc((s) => {
    const n = s.nodes.get(id)
    return Boolean(n?.frame && (n.link ?? []).some(([k, v]) => k === 'mirrors' && v === 'on'))
  })
  if (!on) return null
  return <MirrorsActive id={id} />
})

function MirrorsActive({ id }: { id: string }) {
  const node = useDoc((s) => s.nodes.get(id))
  const project = useDoc((s) => s.project?.id)
  const zoom = useUi((s) => s.zoom)
  const screens = useDesign((s) => (project ? s.byProject[project]?.screens : undefined))
  if (!node?.frame) return null
  const fb = toBox(node.frame)
  const own = fb.w
  const list = (screens ?? []).filter((s) => s.width && Math.abs(s.width - own) > 1)
  let x = fb.x + own + 64
  return (
    <>
      {list.map((s) => {
        const at = x
        x += (s.width ?? 0) + 64
        return (
          <div key={s.id}>
            <div
              className="absolute whitespace-nowrap text-ink-3"
              style={{ left: at, top: fb.y - 18 / zoom, fontSize: 11.5 / zoom, lineHeight: `${16 / zoom}px` }}
              data-mirror-label
            >
              {node.name ?? 'Frame'} · {s.name} {s.width}
            </div>
            <FrameView id={id} mirror={{ w: s.width ?? 0, x: at, y: fb.y }} />
          </div>
        )
      })}
    </>
  )
}
