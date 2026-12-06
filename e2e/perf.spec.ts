// SPDX-License-Identifier: AGPL-3.0-only
/**
 * BUILD §7 frame-rate budgets on a 5,000-layer page (browser preview): pan and zoom, and an agent
 * streaming edits at 60 Hz. Frame times are reported always; they are asserted with PERF=1 on a
 * real machine (shared CI runners are too noisy to gate on).
 */

import { expect, type Page, test } from '@playwright/test'

test.describe.configure({ mode: 'serial' })
test.setTimeout(90_000)

/** Runs `drive` for `ms` and returns frame-time percentiles from requestAnimationFrame. */
async function frames(page: Page, ms: number, drive: string) {
  return page.evaluate(
    async ([dur, code]) => {
      const times: number[] = []
      let last = performance.now()
      let run = true
      const tick = (t: number) => {
        times.push(t - last)
        last = t
        if (run) requestAnimationFrame(tick)
      }
      requestAnimationFrame(tick)
      const fn = new Function('t', code as string) as (t: number) => void
      const start = performance.now()
      await new Promise<void>((done) => {
        const step = () => {
          const t = performance.now() - start
          if (t > (dur as number)) return done()
          fn(t)
          requestAnimationFrame(step)
        }
        step()
      })
      run = false
      const s = times.slice(5).sort((a, b) => a - b)
      const q = (p: number) => s[Math.min(s.length - 1, Math.floor(s.length * p))] ?? 0
      return { p50: q(0.5), p95: q(0.95), n: s.length }
    },
    [ms, drive],
  )
}

test('pan and zoom hold 60 fps on 5,000 layers', async ({ page }) => {
  await page.goto('/?stress=5000')
  await expect(page.getByRole('treeitem', { name: 'Stress 1', exact: true })).toBeVisible({ timeout: 30_000 })
  await page.waitForTimeout(1500)
  const canvas = page.getByRole('application', { name: 'Canvas' })
  const box = await canvas.boundingBox()
  if (!box) throw new Error('no canvas')
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  const r = await frames(
    page,
    3000,
    `const el = document.querySelector('[aria-label="Canvas"]');
     const r = el.getBoundingClientRect();
     el.dispatchEvent(new WheelEvent('wheel', { deltaX: Math.sin(t / 300) * 30, deltaY: Math.cos(t / 300) * 30, ctrlKey: Math.floor(t / 500) % 2 === 1, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2, bubbles: true, cancelable: true }))`,
  )
  console.log(`pan/zoom frame ms p50 ${r.p50.toFixed(1)} p95 ${r.p95.toFixed(1)} (${r.n} frames)`)
  if (process.env.PERF) expect(r.p95).toBeLessThan(1000 / 55)
})

test('an agent stream at 60 Hz holds 60 fps', async ({ page }) => {
  await page.goto('/?stress=5000')
  await expect(page.getByRole('treeitem', { name: 'Stress 1', exact: true })).toBeVisible({ timeout: 30_000 })
  await page.waitForTimeout(1500)
  const r = await frames(
    page,
    3000,
    `const { useDoc } = window.__beryl; const s = useDoc.getState();
     const texts = [...s.nodes.values()].filter((n) => n.kind === 'text').slice(0, 200);
     const n = texts[Math.floor(t / 16) % texts.length];
     s.ops(n.root, [{ op: 'set_text', id: n.id, text: 'Card ' + Math.round(t) }, { op: 'set_styles', id: n.id, styles: { color: t % 2 ? '#2a6f97' : '#0f1d2b' } }]);`,
  )
  console.log(`agent stream frame ms p50 ${r.p50.toFixed(1)} p95 ${r.p95.toFixed(1)} (${r.n} frames)`)
  if (process.env.PERF) expect(r.p95).toBeLessThan(1000 / 55)
})
