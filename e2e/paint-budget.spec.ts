// SPDX-License-Identifier: AGPL-3.0-only
/**
 * D-256: frames never take the graphics memory Beryl's own panels need. Frames off screen paint
 * nothing, and the world is only held as one layer while it moves.
 */

import { expect, test } from '@playwright/test'

test('frames off screen paint nothing and come back; the world is a layer only while it moves', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  const first = page.locator('iframe.frame-view').first()
  await expect(first).toHaveCSS('visibility', 'visible')
  const world = page.locator('.canvas-world')
  await expect(world).toHaveCSS('will-change', 'auto')
  const pan = (x: number) =>
    page.evaluate((panX) => {
      type W = { __beryl: { useUi: { getState: () => { panX: number; setView: (v: object) => void } } } }
      const s = (window as unknown as W).__beryl.useUi.getState()
      s.setView({ panX: s.panX + panX })
    }, x)
  await pan(20_000)
  await expect(first).toHaveCSS('visibility', 'hidden')
  await pan(-20_000)
  await expect(first).toHaveCSS('visibility', 'visible')

  const box = await page.getByRole('application', { name: 'Canvas' }).boundingBox()
  if (!box) throw new Error('no canvas')
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  // The layer lasts a moment, so what it was is noted as the canvas starts and stops moving.
  await world.evaluate((el) => {
    const seen: string[] = []
    Object.assign(window, { __seen: seen })
    new MutationObserver(() => seen.push(getComputedStyle(el).willChange)).observe(document.documentElement, {
      attributeFilter: ['data-canvas-moving'],
    })
  })
  await page.mouse.wheel(0, 40)
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { __seen: string[] }).__seen))
    .toEqual(['transform', 'auto'])
  await expect(world).toHaveCSS('will-change', 'auto')
})
