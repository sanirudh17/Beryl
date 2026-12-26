// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The tools sit in a pill at the bottom of the canvas by default (D-194). The pill shares the
 * bottom row with the zoom cluster and the minimap and never covers them; a narrow canvas puts
 * the tools on its left edge; the Tools setting can move them back to the left rail.
 */

import { expect, type Page, test } from '@playwright/test'

type Box = { x: number; y: number; width: number; height: number }

const overlaps = (a: Box, b: Box) =>
  a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}

async function boxes(page: Page) {
  const tools = await page.getByRole('toolbar', { name: 'Tools' }).boundingBox()
  const zoom = await page.getByRole('button', { name: /^Zoom \d+%/ }).boundingBox()
  const minimapToggle = await page
    .getByRole('button', { name: /minimap/i })
    .first()
    .boundingBox()
  const minimap = await page.getByLabel(/^Minimap/).boundingBox()
  if (!tools || !zoom || !minimapToggle) throw new Error('bottom controls missing')
  return { tools, zoom, minimapToggle, minimap }
}

test('by default the tools are a horizontal pill that clears the zoom cluster and the minimap', async ({ page }) => {
  await open(page)
  const bar = page.getByRole('toolbar', { name: 'Tools' })
  await expect(bar).toHaveAttribute('aria-orientation', 'horizontal')
  const b = await boxes(page)
  expect(overlaps(b.tools, b.zoom)).toBe(false)
  expect(overlaps(b.tools, b.minimapToggle)).toBe(false)
  if (b.minimap) expect(overlaps(b.tools, b.minimap)).toBe(false)
  // At least 12 px between the pill and the cluster.
  expect(b.minimapToggle.x - (b.tools.x + b.tools.width)).toBeGreaterThanOrEqual(12)
  // Same band as the cluster.
  expect(Math.abs(b.tools.y + b.tools.height - (b.zoom.y + b.zoom.height))).toBeLessThanOrEqual(6)
})

test('on a narrow canvas the pill moves aside, and then stands on the left edge', async ({ page }) => {
  await open(page)
  for (const width of [1180, 1000, 860]) {
    await page.setViewportSize({ width, height: 800 })
    await page.waitForTimeout(150)
    const bar = page.getByRole('toolbar', { name: 'Tools' })
    const b = await boxes(page)
    expect(overlaps(b.tools, b.zoom), `${width}px`).toBe(false)
    expect(overlaps(b.tools, b.minimapToggle), `${width}px`).toBe(false)
    if (b.minimap) expect(overlaps(b.tools, b.minimap), `${width}px`).toBe(false)
    if (width === 860) await expect(bar).toHaveAttribute('aria-orientation', 'vertical')
  }
})

test('fitting a page on a narrow canvas keeps its frames clear of the tools', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 800 })
  await open(page)
  await page.waitForTimeout(150)
  await expect(page.getByRole('toolbar', { name: 'Tools' })).toHaveAttribute('aria-orientation', 'vertical')
  await page.keyboard.press('f')
  await page.waitForTimeout(150)
  const { tools } = await boxes(page)
  const frames = await page.locator('iframe.frame-view').all()
  const lefts = await Promise.all(frames.map(async (f) => (await f.boundingBox())?.x ?? 0))
  expect(Math.min(...lefts)).toBeGreaterThanOrEqual(tools.x + tools.width)
})

test('the Tools setting puts them back in the left rail', async ({ page }) => {
  await open(page)
  await page.keyboard.press('Control+,')
  await page.getByRole('radiogroup', { name: 'Tools' }).getByRole('radio', { name: 'Left' }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('toolbar', { name: 'Tools' })).toHaveAttribute('aria-orientation', 'vertical')
  // The rail is beside the left panel, above the canvas, not over it.
  const rail = await page.getByRole('toolbar', { name: 'Tools' }).boundingBox()
  const layers = await page.getByRole('tree').first().boundingBox()
  expect((rail?.x ?? 0) > (layers?.x ?? 0) + (layers?.width ?? 0)).toBe(true)
})

test('with the agent docked at the bottom the pill stays above it', async ({ page }) => {
  await page.goto('/?agents')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.getByRole('button', { name: 'Connect AI' }).click()
  await page.getByRole('button', { name: 'Agent layout' }).click()
  await page.getByRole('menuitem', { name: 'Dock at the bottom' }).click()
  await expect(page.locator('main[data-dock-moving]')).toHaveCount(0)
  const tools = await page.getByRole('toolbar', { name: 'Tools' }).boundingBox()
  const dock = await page.getByRole('region', { name: 'Agent' }).boundingBox()
  expect((tools?.y ?? 0) + (tools?.height ?? 0)).toBeLessThanOrEqual(dock?.y ?? 0)
})

test('with the pen on, the tools, the zoom cluster and the panels still take clicks', async ({ page }) => {
  await open(page)
  const bar = page.getByRole('toolbar', { name: 'Tools' })
  await bar.getByRole('button', { name: /^Pen/ }).click()
  await expect(page.getByRole('application', { name: 'Pen' })).toBeVisible()
  // A real click at the button's place: the pen's layer must not be the one under it.
  const select = bar.getByRole('button', { name: /^Move/ })
  await select.click({ trial: true })
  await select.click()
  await expect(page.getByRole('application', { name: 'Pen' })).toHaveCount(0)
  await bar.getByRole('button', { name: /^Pen/ }).click()
  await page.getByRole('button', { name: /^Zoom \d+%/ }).click()
  await page.keyboard.press('Escape')
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click()
})

test('dragging the minimap past the frames keeps its rectangle on the map', async ({ page }) => {
  await open(page)
  const map = page.getByLabel(/^Minimap/)
  const box = await map.boundingBox()
  if (!box) throw new Error('no minimap')
  const rect = () =>
    map.evaluate((m) => {
      const r = (m.querySelector('.minimap-view') as HTMLElement).style
      return { left: Number.parseFloat(r.left), width: Number.parseFloat(r.width) }
    })
  const r0 = await rect()
  const sx = box.x + r0.left + r0.width / 2
  const sy = box.y + box.height / 2
  await page.mouse.move(sx, sy)
  await page.mouse.down()
  // Well past the map's right edge: the map grows to take the rectangle in (D-204).
  for (let i = 1; i <= 12; i++) await page.mouse.move(sx + i * 25, sy)
  const r1 = await rect()
  await page.mouse.up()
  expect(r1.left).toBeGreaterThan(r0.left)
  expect(r1.left + r1.width).toBeLessThanOrEqual(box.width + 1)
})
