// SPDX-License-Identifier: AGPL-3.0-only
/** Frame presets (0.4.0) and the layer menu: the frame tool lists sizes, a click adds that frame; right-click opens the layer menu. */

import { expect, type Page, test } from '@playwright/test'

type Doc = { nodes: Map<string, { name?: string; parent?: string | null; frame?: { w?: number; h?: number } }> }
const framesNamed = (page: Page, name: string) =>
  page.evaluate((name) => {
    const { nodes } = (window as never as { __beryl: { useDoc: { getState: () => Doc } } }).__beryl.useDoc.getState()
    return [...nodes.values()].filter((n) => !n.parent && n.name === name).map((n) => [n.frame?.w, n.frame?.h])
  }, name)

test('the frame tool lists presets and a click adds that frame', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page
    .locator('main')
    .first()
    .click({ position: { x: 5, y: 300 } })
  await page.keyboard.press('Escape')
  await page.keyboard.press('f')
  const list = page.locator('[data-frame-presets]')
  await expect(list).toBeVisible()
  await expect(list.getByText('iPhone 16', { exact: true })).toBeVisible()
  await list.getByRole('button', { name: /iPhone 16 393 × 852/ }).click()
  await expect.poll(() => framesNamed(page, 'iPhone 16')).toEqual([[393, 852]])
  // The new frame is selected, and its Size menu names the preset; the button turns it.
  await expect(page.getByRole('button', { name: 'Frame size: iPhone 16' })).toBeVisible()
  await page.getByRole('button', { name: 'Make landscape' }).click()
  await expect.poll(() => framesNamed(page, 'iPhone 16')).toEqual([[852, 393]])
})

test('right-click on a layer opens the layer menu', async ({ page }) => {
  await page.goto('/')
  const row = page.getByRole('treeitem', { name: /Home — Desktop/ })
  await expect(row).toBeVisible()
  await row.click({ button: 'right' })
  const menu = page.locator('[data-layer-menu]')
  await expect(menu).toBeVisible()
  await expect(menu.getByText('Copy as code')).toBeVisible()
  await expect(menu.getByText('Duplicate')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(menu).toBeHidden()
  // Its items work: from Layers, and from a right-click on the canvas itself.
  await row.click({ button: 'right' })
  await menu.getByText('Duplicate').click()
  await expect(menu).toBeHidden()
  const copy = page.getByRole('treeitem', { name: /Home — Desktop copy/ })
  await expect(copy).toBeVisible()
  await copy.click()
  const tile = await page.locator('iframe[title="Home — Desktop copy"]').first().boundingBox()
  if (!tile) throw new Error('no frame')
  await page.mouse.click(tile.x + tile.width / 2, tile.y + tile.height / 2, { button: 'right' })
  await expect(menu).toBeVisible()
  await menu.getByText('Delete').click()
  await expect(copy).toHaveCount(0)
})
