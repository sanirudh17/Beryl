// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Talk while you point (D-270): record, note each layer picked meanwhile, and hand back one
 * message with the layers named where they were pointed at. The model loads on first use and goes
 * again after two quiet minutes; it holds a few hundred megabytes.
 */

import { convertFileSrc } from '@tauri-apps/api/core'
import { create } from 'zustand'
import { useAgentSession } from '../agents/session'
import { commands } from '../bindings'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { type Pointed, type Word, weave } from './weave'

const FILES = [
  'config.json',
  'generation_config.json',
  'preprocessor_config.json',
  'tokenizer_config.json',
  'tokenizer.json',
  'onnx/encoder_model_quantized.onnx',
  'onnx/decoder_model_merged_quantized.onnx',
]
export const LONGEST_S = 180
const QUIET_MS = 120_000

export type TalkState = 'off' | 'recording' | 'hearing'
export const useTalk = create<{ state: TalkState; since: number; pointed: number }>(() => ({
  state: 'off',
  since: 0,
  pointed: 0,
}))

let worker: Worker | null = null
let ready: Promise<void> | null = null
let rest: ReturnType<typeof setTimeout> | undefined
let tape: {
  rec: MediaRecorder
  parts: Blob[]
  stream: MediaStream
  points: Pointed[]
  t0: number
  stop: () => void
} | null = null

async function speechFile(name: string): Promise<ArrayBuffer> {
  // convertFileSrc escapes the slash in a name; the address needs it as it is.
  const r = await fetch(`${convertFileSrc('', 'beryl-media')}speech/${name}`)
  if (!r.ok) throw new Error(await r.text())
  return r.arrayBuffer()
}

const drop = () => {
  worker?.terminate()
  worker = null
  ready = null
}

function ask<T>(msg: unknown, move: Transferable[]): Promise<T> {
  return new Promise((ok, no) => {
    const w = worker
    if (!w) return no(new Error('the speech model is not loaded'))
    w.onmessage = (e: MessageEvent<{ error?: string } & T>) => (e.data.error ? no(new Error(e.data.error)) : ok(e.data))
    w.onerror = (e) => no(new Error(e.message || 'the speech model stopped'))
    w.postMessage(msg, move)
  })
}

function load(): Promise<void> {
  clearTimeout(rest)
  ready ??= (async () => {
    worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' })
    const list = await Promise.all(FILES.map((name) => speechFile(name)))
    await ask({ files: Object.fromEntries(FILES.map((n, i) => [n, list[i]])) }, list)
  })().catch((e) => {
    drop()
    throw e
  })
  return ready
}

export async function startTalking() {
  if (useTalk.getState().state !== 'off') return
  const stream = await navigator.mediaDevices
    .getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } })
    .catch(() => {
      throw new Error('Beryl cannot hear a microphone. Check it is connected and allowed in Windows privacy settings.')
    })
  // Loads while the user talks, so there is less to wait for after.
  load().catch(() => {})
  const rec = new MediaRecorder(stream)
  const t0 = performance.now()
  const points: Pointed[] = []
  const off = useSel.subscribe((s, was) => {
    if (s.ids === was.ids) return
    for (const id of s.ids.filter((x) => !was.ids.includes(x)).slice(0, 4)) {
      const n = useDoc.getState().nodes.get(id)
      if (n) points.push({ id, name: layerName(n), at: (performance.now() - t0) / 1000 })
    }
    useTalk.setState({ pointed: new Set(points.map((p) => p.id)).size })
  })
  const limit = setTimeout(() => window.dispatchEvent(new Event('beryl:talk-limit')), LONGEST_S * 1000)
  const parts: Blob[] = []
  rec.ondataavailable = (e) => e.data.size && parts.push(e.data)
  rec.start(1000)
  tape = {
    rec,
    parts,
    stream,
    points,
    t0,
    stop: () => {
      off()
      clearTimeout(limit)
      for (const t of stream.getTracks()) t.stop()
    },
  }
  useTalk.setState({ state: 'recording', since: Date.now(), pointed: 0 })
}

/** Ends the recording; the message, or null when nothing was said or it is dropped. */
export async function stopTalking(keep = true): Promise<string | null> {
  const t = tape
  if (!t) return null
  tape = null
  const ended = new Promise<void>((ok) => {
    t.rec.onstop = () => ok()
  })
  if (t.rec.state !== 'inactive') t.rec.stop()
  else t.rec.onstop?.(new Event('stop'))
  await ended
  t.stop()
  if (!keep) {
    useTalk.setState({ state: 'off' })
    return null
  }
  useTalk.setState({ state: 'hearing' })
  try {
    const ctx = new AudioContext({ sampleRate: 16000 })
    const sound = await ctx.decodeAudioData(await new Blob(t.parts, { type: t.rec.mimeType }).arrayBuffer())
    void ctx.close()
    const audio = sound.getChannelData(0).slice()
    // Whisper makes words up for silence.
    const loud = audio.reduce((m, v) => Math.max(m, Math.abs(v)), 0) > 0.01
    if (!loud) return null
    await load()
    const { words } = await ask<{ words: Word[] }>({ audio }, [audio.buffer])
    const said = words.filter((w) => !/^[[(].*[\])]$/.test(w.text))
    if (!said.length) return null
    for (const p of t.points) useAgentSession.getState().mention({ id: p.id, name: p.name })
    return weave(said, t.points)
  } finally {
    useTalk.setState({ state: 'off' })
    clearTimeout(rest)
    rest = setTimeout(drop, QUIET_MS)
  }
}

export const speechModel = () => commands.speechModel()
