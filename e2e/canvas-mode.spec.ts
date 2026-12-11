// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The full-screen canvas (D-198): the canvas fills the workspace edge to edge, the panels float
 * over it, zoom-to-fit keeps the design clear of them, and the setting and command switch it.
 * Screens in four appearances, both modes, with SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

type S = { panels: { canvas: 'framed' | 'full' } }
type W = {
  __beryl: {
    useSettings: {
      getState: () => { settings: S; update: (f: (s: S) => S) => void }
    }
  }
}

async function setMode(page: Page, canvas: 'framed' | 'full') {
  await page.evaluate((canvas) => {
    const st = (window as unknown as W).__beryl.useSettings.getState()
    st.update((s) => ({ ...s, panels: { ...s.panels, canvas } }))
  }, canvas)
  await page.waitForTimeout(300)
}

const boxOf = (page: Page, sel: string) =>
  page
    .locator(sel)
    .first()
    .evaluate((e) => {
      const r = e.getBoundingClientRect()
      return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) }
    })

test('full screen: the canvas fills the workspace; framed glass keeps its sheet', async ({ page }) => {
  await page.goto('/?material=glass')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  const sheet = '.canvas-sheet'
  const framed = await boxOf(page, sheet)
  const mainFramed = await boxOf(page, 'main.workspace')
  expect(framed.w).toBeLessThan(mainFramed.w - 400)

  await setMode(page, 'full')
  await expect(page.locator('main.workspace')).toHaveAttribute('data-canvas-mode', 'full')
  const main = await boxOf(page, 'main.workspace')
  const canvas = await boxOf(page, sheet)
  expect(canvas).toEqual(main)
  // Edge to edge across the window.
  expect(main.x).toBe(0)
  expect(main.w).toBe(page.viewportSize()?.width)
  // The panels float above the canvas, frosted.
  const left = page.locator('.island[data-docked]').first()
  await expect(left).toBeVisible()
  expect(await left.evaluate((e) => getComputedStyle(e).backdropFilter)).toContain('blur')

  // Zoom to fit keeps the frames clear of the panels.
  await page.locator(sheet).click({ position: { x: canvas.w / 2, y: canvas.h - 120 } })
  await page.keyboard.press('Shift+!')
  await page.waitForTimeout(500)
  const islands = await page.locator('.island[data-docked]').evaluateAll((els) =>
    els.map((e) => {
      const r = e.getBoundingClientRect()
      return { l: r.left, r: r.right }
    }),
  )
  const leftEdge = Math.min(...islands.map((i) => i.r).filter((r) => r < 600))
  const rightEdge = Math.max(...islands.map((i) => i.l).filter((l) => l > 600))
  const frames = await page.locator('.frame-view').evaluateAll((els) =>
    els.map((e) => {
      const r = e.getBoundingClientRect()
      return { l: r.left, r: r.right }
    }),
  )
  expect(frames.length).toBeGreaterThan(0)
  for (const f of frames) {
    expect(f.l).toBeGreaterThanOrEqual(leftEdge)
    expect(f.r).toBeLessThanOrEqual(rightEdge)
  }

  await setMode(page, 'framed')
  await expect(page.locator('main.workspace')).not.toHaveAttribute('data-canvas-mode', 'full')
})

test('the setting and the command switch the canvas mode', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.keyboard.press('Control+k')
  await page.keyboard.type('Full-screen canvas')
  await page.locator('[cmdk-item]', { hasText: 'Full-screen canvas' }).click()
  await expect(page.locator('main.workspace')).toHaveAttribute('data-canvas-mode', 'full')
  await page.keyboard.press('Control+k')
  await page.getByRole('combobox', { name: 'Command palette' }).fill('Framed canvas')
  await page.locator('[cmdk-item]', { hasText: 'Framed canvas' }).click()
  await expect(page.locator('main.workspace')).not.toHaveAttribute('data-canvas-mode', 'full')
  expect(
    await page.evaluate(() => (window as unknown as W).__beryl.useSettings.getState().settings.panels.canvas),
  ).toBe('framed')
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`screen: ${theme} ${material}, both modes`, async ({ page }) => {
    test.skip(!process.env.SCREENS)
    await page.goto(`/?theme=${theme}&material=${material}`)
    await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
    for (const mode of ['framed', 'full'] as const) {
      await setMode(page, mode)
      await page.keyboard.press('Shift+!')
      await page.waitForTimeout(500)
      await page.screenshot({ path: `docs/screens/16-cape/canvas-${mode}-${theme}-${material}.png` })
    }
  })
}
