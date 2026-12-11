// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 11 (D-165): materials draw in the frame. Liquid glass is a real SVG displacement filter
 * from a Worker-made map; frost, shaders and the legibility layer work; and 8 glass layers hold
 * the frame budget while one is dragged (asserted with PERF=1, like the other budgets).
 */

import { expect, type Page, test } from '@playwright/test'

type N = { id: string; kind: string; tag: string; name?: string | null; parent: string | null }
type W = {
  __beryl: {
    useDoc: {
      getState: () => { nodes: Map<string, N>; ops: (frame: string, ops: unknown[]) => Promise<unknown> }
    }
    useSel: { getState: () => { set: (ids: string[]) => void } }
  }
}

const GRADIENT = 'linear-gradient(135deg, #ff7a59, #6b5bff 50%, #00c2a8)'

async function setup(page: Page, count: number) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
  return page.evaluate(
    async ([count, gradient]) => {
      const w = (window as unknown as W).__beryl
      const f =
        [...w.useDoc.getState().nodes.values()].find((n) => n.kind === 'frame' && n.name === 'Home — Desktop')?.id ?? ''
      const cards = Array.from(
        { length: count as number },
        (_, i) =>
          `<div data-b-name="Glass ${i + 1}" style="position: absolute; left: ${40 + (i % 4) * 230}px; top: ${80 + Math.floor(i / 4) * 200}px; width: 200px; height: 140px; border-radius: 24px"><p style="margin: 0px; padding: 16px; color: #ffffff">Card ${i + 1}</p></div>`,
      ).join('')
      await w.useDoc.getState().ops(f, [
        {
          op: 'insert_html',
          parent: f,
          html: `<section data-b-name="Stage" style="position: relative; height: 520px; background: ${gradient}">${cards}</section>`,
          position: 'first',
        },
      ])
      const ids = [...w.useDoc.getState().nodes.values()]
        .filter((n) => /^Glass \d+$/.test(n.name ?? ''))
        .map((n) => n.id)
      return { f, ids }
    },
    [count, GRADIENT] as const,
  )
}

const inFrame = (page: Page) => page.locator('iframe[title="Home — Desktop"]').first().contentFrame()

test('liquid glass is a displacement filter; frost, shader and readable text draw (D-165)', async ({ page }) => {
  const { ids } = await setup(page, 3)
  await page.evaluate((id) => (window as unknown as W).__beryl.useSel.getState().set([id]), ids[0] ?? '')
  await page.getByRole('button', { name: 'Material', exact: true }).click()
  const section = page.locator('[data-material-section]')
  await section.getByRole('button', { name: 'Material: None' }).click()
  await page.getByRole('menuitemradio', { name: 'Liquid glass' }).click()
  await expect(section.getByRole('button', { name: 'Preset: Regular' })).toBeVisible()
  const frame = inFrame(page)
  const glass = frame.locator(`[data-b-id="${ids[0]}"]`)
  await expect.poll(() => glass.evaluate((e) => getComputedStyle(e).backdropFilter)).toContain('url(')
  const filter = frame.locator(`#b-mat-defs filter[id="b-glass-${ids[0]}"]`)
  await expect(filter.locator('feDisplacementMap').first()).toBeAttached()
  await expect(filter.locator('feImage')).toHaveAttribute('href', /^data:image\/png;base64,/)

  // Frosted and shader layers, and text kept readable over a bright background.
  await page.evaluate(
    async ([a, b, f]) => {
      const w = (window as unknown as W).__beryl
      const frame = [...w.useDoc.getState().nodes.values()].find((n) => n.name === 'Home — Desktop')?.id ?? f
      await w.useDoc.getState().ops(frame, [
        {
          op: 'set_material',
          ids: [a],
          material: { kind: 'frosted', blur: '20', contrast: 'on', tint: '#ffffff', 'tint-amount': '60' },
        },
        {
          op: 'set_material',
          ids: [b],
          material: { kind: 'shader', shader: 'aurora', colors: '#7c5cff, #00c2ff, #ff7ab6', speed: '0' },
        },
      ])
    },
    [ids[1] ?? '', ids[2] ?? '', ''] as const,
  )
  const frosted = frame.locator(`[data-b-id="${ids[1]}"]`)
  await expect.poll(() => frosted.evaluate((e) => getComputedStyle(e).backdropFilter)).toContain('blur(20px)')
  // White text on a 60% white frost needs a dark veil to read.
  await expect
    .poll(() => frosted.evaluate((e) => getComputedStyle(e).getPropertyValue('--b-scrim')))
    .toMatch(/rgb\(0 0 0 \/ 0\.\d+\)/)
  const shader = frame.locator(`[data-b-id="${ids[2]}"]`)
  await expect.poll(() => shader.evaluate((e) => getComputedStyle(e).backgroundImage)).toContain('data:image/jpeg')
})

test('eight glass layers hold the frame budget while one is dragged (D-165)', async ({ page }) => {
  test.setTimeout(60_000)
  const { f, ids } = await setup(page, 8)
  await page.evaluate(
    async ([f, ids]) => {
      const w = (window as unknown as W).__beryl
      await w.useDoc
        .getState()
        .ops(f as string, [{ op: 'set_material', ids, material: { preset: 'regular', kind: 'glass' } }])
    },
    [f, ids] as const,
  )
  const frame = inFrame(page)
  await expect(frame.locator('#b-mat-defs filter')).toHaveCount(8, { timeout: 10_000 })
  await page.waitForTimeout(500)
  const r = await page.evaluate(
    async ([f, id]) => {
      const w = (window as unknown as W).__beryl
      const times: number[] = []
      let last = performance.now()
      let run = true
      const tick = (t: number) => {
        times.push(t - last)
        last = t
        if (run) requestAnimationFrame(tick)
      }
      requestAnimationFrame(tick)
      const start = performance.now()
      // A drag: the layer moves every frame for two seconds, as the move tool writes it.
      await new Promise<void>((done) => {
        const step = () => {
          const t = performance.now() - start
          if (t > 2000) return done()
          void w.useDoc.getState().ops(f as string, [
            {
              op: 'set_styles',
              id,
              styles: { left: `${Math.round(40 + 300 * (0.5 + 0.5 * Math.sin(t / 300)))}px` },
            },
          ])
          requestAnimationFrame(step)
        }
        step()
      })
      run = false
      const s = times.slice(5).sort((a, b) => a - b)
      const q = (p: number) => s[Math.min(s.length - 1, Math.floor(s.length * p))] ?? 0
      return { p50: q(0.5), p95: q(0.95), n: s.length }
    },
    [f, ids[0] ?? ''] as const,
  )
  console.log(`glass drag frame ms p50 ${r.p50.toFixed(1)} p95 ${r.p95.toFixed(1)} (${r.n} frames)`)
  expect(r.n).toBeGreaterThan(30)
  // 16.7 ms is every frame at 60 Hz; rAF timestamps jitter by a few tenths, a dropped frame is 33 ms.
  if (process.env.PERF) expect(r.p95).toBeLessThanOrEqual(16.7 + 0.5)
})

test('custom GLSL: the editor refuses a broken shader with its line and applies a working one (D-197)', async ({
  page,
}) => {
  const { f, ids } = await setup(page, 1)
  const id = ids[0] ?? ''
  await page.evaluate(
    async ([f, id]) => {
      const w = (window as unknown as W).__beryl
      await w.useDoc
        .getState()
        .ops(f, [{ op: 'set_material', ids: [id], material: { kind: 'shader', shader: 'warp' } }])
      w.useSel.getState().set([id])
    },
    [f, id] as const,
  )
  const panel = page.locator('[data-material-section]')
  await panel.getByRole('button', { name: /^Shader:/ }).click()
  await page.getByRole('menuitemradio', { name: 'Custom GLSL' }).click()
  const box = panel.getByRole('textbox', { name: 'GLSL' })
  await expect(box).toHaveValue(/void main\(\)/)
  const mat = () =>
    page.evaluate((id) => {
      const n = (
        window as unknown as {
          __beryl: { useDoc: { getState: () => { nodes: Map<string, { mat?: [string, string][] }> } } }
        }
      ).__beryl.useDoc
        .getState()
        .nodes.get(id)
      return Object.fromEntries(n?.mat ?? [])
    }, id)
  await expect.poll(async () => (await mat()).shader).toBe('custom')
  const before = (await mat()).glsl
  // A missing semicolon: refused, the line named, nothing written.
  await box.fill('void main() {\n  vec3 a = c0;\n  o = vec4(a, 1.0)\n}')
  await box.press('Control+Enter')
  await expect(panel.getByRole('alert')).toContainText(/Line [34]:/)
  expect((await mat()).glsl).toBe(before)
  // A working one is applied.
  const good = 'void main() {\n  o = vec4(mix(c0, c1, uv.x), 1.0);\n}'
  await box.fill(good)
  await box.press('Control+Enter')
  await expect(panel.getByRole('alert')).toHaveCount(0)
  await expect.poll(async () => (await mat()).glsl).toBe(good)
})
