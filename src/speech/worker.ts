// SPDX-License-Identifier: AGPL-3.0-only
/** Whisper, off the main thread (D-270). Its files come from the main thread; it has no network. */

import { env, pipeline } from '@huggingface/transformers'
import mjs from 'onnxruntime-web/ort-wasm-simd-threaded.mjs?url'
import wasm from 'onnxruntime-web/ort-wasm-simd-threaded.wasm?url'
import type { Word } from './weave'

type In = { files: Record<string, ArrayBuffer> } | { audio: Float32Array }
interface Heard {
  text: string
  chunks?: { text: string; timestamp: [number, number | null] }[]
}
type Listen = (audio: Float32Array, o: Record<string, unknown>) => Promise<Heard>

let listen: Promise<Listen> | null = null

async function load(files: Record<string, ArrayBuffer>): Promise<Listen> {
  env.allowLocalModels = false
  env.useBrowserCache = false
  env.useWasmCache = false
  env.useCustomCache = true
  env.customCache = {
    match: async (key: unknown) => {
      const url = String(key instanceof Request ? key.url : key)
      const name = Object.keys(files).find((f) => url.endsWith(`/${f}`))
      const body = name && files[name]
      return body
        ? new Response(body, { headers: { 'content-length': String(body.byteLength) } })
        : new Response(null, { status: 404 })
    },
    put: async () => {},
  } as unknown as typeof env.customCache
  const onnx = env.backends.onnx as { wasm?: { wasmPaths?: unknown; numThreads?: number } }
  if (onnx.wasm) {
    onnx.wasm.wasmPaths = { mjs: new URL(mjs, self.location.href).href, wasm: new URL(wasm, self.location.href).href }
    onnx.wasm.numThreads = 1
  }
  return (await pipeline('automatic-speech-recognition', 'beryl/whisper-base', {
    device: 'wasm',
    dtype: 'q8',
  })) as unknown as Listen
}

self.onmessage = async (e: MessageEvent<In>) => {
  try {
    if ('files' in e.data) {
      listen = load(e.data.files)
      await listen
      self.postMessage({ loaded: true })
      return
    }
    const run = await listen
    if (!run) throw new Error('the speech model is not loaded')
    const long = e.data.audio.length > 29 * 16000
    const r = await run(e.data.audio, {
      return_timestamps: 'word',
      ...(long && { chunk_length_s: 30, stride_length_s: 5 }),
    })
    const words: Word[] = (r.chunks ?? []).map((c) => ({
      text: c.text.trim(),
      start: c.timestamp[0],
      end: c.timestamp[1] ?? c.timestamp[0] + 0.3,
    }))
    self.postMessage({ words })
  } catch (err) {
    self.postMessage({ error: String(err instanceof Error ? err.message : err) })
  }
}
