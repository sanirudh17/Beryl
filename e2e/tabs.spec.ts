// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Tabs move by dragging (pointer events, D-193): the others slide aside, release keeps the new
 * order, Escape puts the tab back, and Ctrl+Shift+PageDown moves it by keyboard.
 */

import { expect, type Page, test } from '@playwright/test'

const tabs = (page: Page) => page.getByRole('tablist', { name: 'Open files' }).getByRole('tab')
const titles = async (page: Page) => (await tabs(page).allTextContents()).map((t) => t.trim())

async function threeTabs(page: Page) {
  await page.goto('/')
  await expect(tabs(page)).toHaveCount(1)
  await page.getByRole('button', { name: 'New file' }).click()
  await page.getByRole('button', { name: 'New file' }).click()
  await expect(tabs(page)).toHaveCount(3)
  // Let the new tabs finish growing in before measuring them.
  await page.waitForTimeout(450)
}

async function dragTab(page: Page, index: number, dx: number, finish: 'up' | 'escape' = 'up') {
  const box = await tabs(page).nth(index).boundingBox()
  if (!box) throw new Error('tab not visible')
  const y = box.y + box.height / 2
  await page.mouse.move(box.x + 20, y)
  await page.mouse.down()
  for (let i = 1; i <= 10; i++) await page.mouse.move(box.x + 20 + (dx * i) / 10, y)
  if (finish === 'escape') await page.keyboard.press('Escape')
  await page.mouse.up()
}

test('dragging a tab past its neighbours moves it there', async ({ page }) => {
  await threeTabs(page)
  const before = await titles(page)
  const last = await tabs(page).nth(2).boundingBox()
  const first = await tabs(page).nth(0).boundingBox()
  if (!last || !first) throw new Error('tabs not visible')
  await dragTab(page, 0, last.x + last.width - (first.x + 20) - 4)
  await expect.poll(() => titles(page)).toEqual([before[1], before[2], before[0]])
})

test('Escape during a drag puts the tab back, and a drag does not select the tab', async ({ page }) => {
  await threeTabs(page)
  const before = await titles(page)
  const selected = await tabs(page).nth(2).getAttribute('aria-selected')
  expect(selected).toBe('true')
  await dragTab(page, 0, 200, 'escape')
  await expect.poll(() => titles(page)).toEqual(before)
  await expect(tabs(page).nth(2)).toHaveAttribute('aria-selected', 'true')
})

test('Ctrl+Shift+PageUp moves the active tab left', async ({ page }) => {
  await threeTabs(page)
  const before = await titles(page)
  await tabs(page).nth(2).focus()
  await page.keyboard.press('Control+Shift+PageUp')
  await expect.poll(() => titles(page)).toEqual([before[0], before[2], before[1]])
})
