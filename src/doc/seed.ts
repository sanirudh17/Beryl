// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The browser preview's sample page, so the canvas can be seen without the app. Original
 * content: an invented product ("Harbor", a tide-table app) set in plain inline styles.
 */

import { htmlToNodes } from './preview'
import type { NodeData } from './types'

const DESKTOP = `
<header data-b-name="Nav" style="display: flex; align-items: center; justify-content: space-between; padding: 24px 56px">
  <p style="font: 600 17px/1 Inter, system-ui, sans-serif; letter-spacing: -0.01em; color: #0f1d2b">Harbor</p>
  <nav style="display: flex; gap: 28px; font: 500 14px/1 Inter, system-ui, sans-serif; color: #4a5866">
    <div>Tides</div><div>Swells</div><div>Pricing</div>
  </nav>
</header>
<section data-b-name="Hero" style="display: flex; flex-direction: column; gap: 20px; padding: 72px 56px 40px; max-width: 760px">
  <p style="font: 600 12px/1 Inter, system-ui, sans-serif; letter-spacing: 0.08em; text-transform: uppercase; color: #2a6f97">Tide tables, redrawn</p>
  <h1 style="font: 600 60px/1.04 Inter, system-ui, sans-serif; letter-spacing: -0.035em; color: #0f1d2b; margin: 0">Know the water before you <em>leave the house</em>.</h1>
  <p style="font: 400 18px/1.55 Inter, system-ui, sans-serif; color: #4a5866; margin: 0; max-width: 560px">Harbor reads every station on the coast and tells you, in one line, whether the morning is worth the drive.</p>
  <div data-b-name="Actions" style="display: flex; gap: 12px; padding-top: 8px">
    <button style="font: 600 14px/1 Inter, system-ui, sans-serif; color: #ffffff; background: #0f1d2b; border: 0; border-radius: 10px; padding: 14px 20px">Get the app</button>
    <button style="font: 600 14px/1 Inter, system-ui, sans-serif; color: #0f1d2b; background: #e8eef3; border: 0; border-radius: 10px; padding: 14px 20px">See a station</button>
  </div>
</section>
<section data-b-name="Stations" style="display: flex; gap: 16px; padding: 24px 56px 56px">
  <div data-b-name="Card" style="flex: 1; display: flex; flex-direction: column; gap: 6px; padding: 20px; border-radius: 14px; background: #f3f6f8">
    <p style="font: 500 13px/1.3 Inter, system-ui, sans-serif; color: #4a5866; margin: 0">Point Lobos</p>
    <p style="font: 600 28px/1.1 Inter, system-ui, sans-serif; letter-spacing: -0.02em; color: #0f1d2b; margin: 0">+1.8 m</p>
    <p style="font: 400 13px/1.4 Inter, system-ui, sans-serif; color: #2a6f97; margin: 0">High at 06:42</p>
  </div>
  <div data-b-name="Card" style="flex: 1; display: flex; flex-direction: column; gap: 6px; padding: 20px; border-radius: 14px; background: #f3f6f8">
    <p style="font: 500 13px/1.3 Inter, system-ui, sans-serif; color: #4a5866; margin: 0">Half Moon Bay</p>
    <p style="font: 600 28px/1.1 Inter, system-ui, sans-serif; letter-spacing: -0.02em; color: #0f1d2b; margin: 0">+0.4 m</p>
    <p style="font: 400 13px/1.4 Inter, system-ui, sans-serif; color: #2a6f97; margin: 0">Low at 09:15</p>
  </div>
  <div data-b-name="Card" style="flex: 1; display: flex; flex-direction: column; gap: 6px; padding: 20px; border-radius: 14px; background: #0f1d2b">
    <p style="font: 500 13px/1.3 Inter, system-ui, sans-serif; color: #9fb3c4; margin: 0">Pillar Point</p>
    <p style="font: 600 28px/1.1 Inter, system-ui, sans-serif; letter-spacing: -0.02em; color: #ffffff; margin: 0">+2.1 m</p>
    <p style="font: 400 13px/1.4 Inter, system-ui, sans-serif; color: #7cc4e8; margin: 0">Best this week</p>
  </div>
</section>`

const MOBILE = `
<div data-b-name="Status" style="display: flex; justify-content: space-between; padding: 16px 24px 0; font: 600 14px/1 Inter, system-ui, sans-serif; color: #ffffff"><span>9:41</span><span>100%</span></div>
<section data-b-name="Today" style="display: flex; flex-direction: column; gap: 8px; padding: 48px 24px 24px">
  <p style="font: 500 14px/1.3 Inter, system-ui, sans-serif; color: #9fb3c4; margin: 0">Pillar Point · Saturday</p>
  <h2 style="font: 600 40px/1.05 Inter, system-ui, sans-serif; letter-spacing: -0.03em; color: #ffffff; margin: 0">Go at 6:40. The tide is with you.</h2>
</section>
<div data-b-name="Chart" style="margin: 8px 24px; height: 180px; border-radius: 18px; background: linear-gradient(180deg, #1d4e6e 0%, #12324a 100%)"></div>
<div data-b-name="Rows" style="display: flex; flex-direction: column; padding: 16px 24px">
  <div style="display: flex; justify-content: space-between; padding: 14px 0; border-bottom: 1px solid rgba(255,255,255,0.08); font: 400 15px/1.3 Inter, system-ui, sans-serif; color: #dce6ee"><span>High</span><span>06:42 · 2.1 m</span></div>
  <div style="display: flex; justify-content: space-between; padding: 14px 0; border-bottom: 1px solid rgba(255,255,255,0.08); font: 400 15px/1.3 Inter, system-ui, sans-serif; color: #dce6ee"><span>Low</span><span>12:58 · 0.3 m</span></div>
  <div style="display: flex; justify-content: space-between; padding: 14px 0; font: 400 15px/1.3 Inter, system-ui, sans-serif; color: #dce6ee"><span>High</span><span>19:20 · 1.7 m</span></div>
</div>`

function frame(id: string, name: string, order: string, box: NodeData['frame'], bg: string): NodeData {
  return {
    id,
    kind: 'frame',
    tag: 'div',
    parent: null,
    root: id,
    order,
    name,
    role: null,
    attrs: [],
    style: [['background', bg]],
    text: [],
    svg: null,
    hidden: false,
    locked: false,
    frame: box,
    mat: [],
    link: [],
  }
}

/** `?stress=N` in the preview: a page of N layers over 20 frames, for the §7 frame-rate budget. */
function stressPage(id: () => string, total: number): Map<string, NodeData> {
  const nodes: NodeData[] = []
  const frames = 20
  const per = Math.floor(total / frames)
  for (let f = 0; f < frames; f++) {
    const fid = id()
    nodes.push(
      frame(
        fid,
        `Stress ${f + 1}`,
        `o${String(f + 1).padStart(6, '0')}`,
        { x: (f % 5) * 1360, y: Math.floor(f / 5) * 900, w: 1280, h: 820 },
        '#ffffff',
      ),
    )
    const cards = Math.floor(per / 4)
    const html = Array.from(
      { length: cards },
      (_, i) =>
        `<div style="display: flex; flex-direction: column; gap: 4px; width: 140px; padding: 8px; border-radius: 8px; background: #eef2f5"><p style="margin: 0; font-size: 12px; color: #4a5866">Card ${i + 1}</p><p style="margin: 0; font-size: 18px; font-weight: 600; color: #0f1d2b">+${(i % 30) / 10} m</p><div style="height: 6px; border-radius: 3px; background: #2a6f97; width: ${20 + (i % 80)}%"></div></div>`,
    ).join('')
    const grid = `<div data-b-name="Grid" style="display: flex; flex-wrap: wrap; gap: 8px; padding: 16px">${html}</div>`
    nodes.push(...htmlToNodes(grid, fid, fid, id))
  }
  return new Map(nodes.map((n) => [n.id, n]))
}

export function seedPage(id: () => string): Map<string, NodeData> {
  const stress = Number(new URLSearchParams(globalThis.location?.search ?? '').get('stress') ?? 0)
  if (stress > 0) return stressPage(id, stress)
  const a = id()
  const b = id()
  const nodes = [
    frame(a, 'Home — Desktop', 'o000001', { x: 0, y: 0, w: 1280, h: 720 }, '#ffffff'),
    ...htmlToNodes(DESKTOP, a, a, id),
    frame(b, 'Today — Mobile', 'o000002', { x: 1360, y: 0, w: 390, h: 844 }, '#0b1824'),
    ...htmlToNodes(MOBILE, b, b, id),
  ]
  return new Map(nodes.map((n) => [n.id, n]))
}
