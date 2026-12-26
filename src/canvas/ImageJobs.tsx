// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Images an agent is making for a frame (D-222). From the agent's first `generate_image` call (the
 * prompt) to its second (the picture), the layer the image is going into shows a quiet shimmer and
 * a label with the prompt, so the canvas says what is coming and where. A failure says why for a
 * few seconds, then goes; a placeholder the agent never fills goes after a few minutes.
 */

import { useEffect } from 'react'
import { create } from 'zustand'
import { useShallow } from 'zustand/react/shallow'
import { frameBox, useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { useMeasure } from './measure'
import { worldRect } from './selection'

interface Job {
  id: string
  project: string
  page: string
  frame: string
  layer: string
  state: 'start' | 'done' | 'error'
  prompt: string
  error: string | null
}

/** How long a placeholder waits for its picture, and how long a failure stays. */
const WAIT_MS = 5 * 60_000
const ERROR_MS = 5000

export const useImageJobs = create<{ jobs: (Job & { at: number })[]; put: (j: Job) => void }>((set, get) => ({
  jobs: [],
  put: (j) => {
    const rest = get().jobs.filter((x) => x.id !== j.id)
    if (j.state === 'done') return set({ jobs: rest })
    const at = Date.now()
    set({ jobs: [...rest, { ...j, at }] })
    // Only this very entry goes: a later call for the same job resets the clock.
    const drop = () => set({ jobs: get().jobs.filter((x) => !(x.id === j.id && x.at === at)) })
    setTimeout(drop, j.state === 'error' ? ERROR_MS : WAIT_MS)
  },
}))

let listening = false
async function listenJobs() {
  if (!inTauri || listening) return
  listening = true
  const { listen } = await import('@tauri-apps/api/event')
  await listen<Job>('image-generating', (e) => useImageJobs.getState().put(e.payload))
}

export function ImageJobs() {
  useEffect(() => void listenJobs(), [])
  const hasJobs = useImageJobs((s) => s.jobs.length > 0)
  if (!hasJobs) return null
  return <ImageJobsActive />
}

function ImageJobsActive() {
  const jobs = useImageJobs((s) => s.jobs)
  const project = useDoc((s) => s.project?.id)
  const pageId = useDoc((s) => s.pageId)
  const nodes = useDoc((s) => s.nodes)
  const { zoom, panX, panY } = useUi(useShallow((s) => ({ zoom: s.zoom, panX: s.panX, panY: s.panY })))
  useMeasure((s) => s.v)
  const here = jobs.filter((j) => j.project === project && j.page === pageId)
  if (!here.length) return null
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden" aria-live="polite">
      {here.map((j) => {
        const r =
          worldRect(j.layer) ??
          (() => {
            const f = nodes.get(j.frame)
            return f ? frameBox(f) : null
          })()
        if (!r) return null
        const left = panX + r.x * zoom
        const top = panY + r.y * zoom
        return (
          <div
            key={j.id}
            className="image-job absolute"
            data-state={j.state}
            style={{ left, top, width: r.w * zoom, height: r.h * zoom }}
          >
            <span className="image-job-label pop glass-pop" role="status">
              {j.state === 'error' ? <I.alert size={14} /> : <I.aiImage size={14} className="image-job-icon" />}
              <span className="truncate">
                {j.state === 'error' ? (j.error ?? 'The image could not be made') : j.prompt || 'Placing the image…'}
              </span>
            </span>
          </div>
        )
      })}
    </div>
  )
}
