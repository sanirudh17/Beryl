// SPDX-License-Identifier: AGPL-3.0-only
/** Home's sort, grid or list layout and greeting (0.4.0): chosen once, kept across visits. */

import { expect, type Page, test } from '@playwright/test'

const home = (page: Page) => page.getByRole('button', { name: 'All projects' })

test('sort by name, list layout, and the plain title', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  for (let i = 0; i < 2; i++) {
    await home(page).click()
    await page.getByRole('button', { name: 'New project' }).first().click()
    await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
  }
  await home(page).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(/^Good (morning|afternoon|evening)$/)

  // Name: A to Z (the newest-opened came first before).
  const names = () =>
    page
      .locator('section[aria-label="Projects"] li [aria-label^="Open "]')
      .evaluateAll((els) => els.map((e) => e.getAttribute('aria-label')?.replace('Open ', '')))
  await page.getByRole('button', { name: /^Sort:/ }).click()
  await page.getByRole('menuitemradio', { name: 'Name' }).click()
  await expect.poll(names).toEqual(['Untitled project', 'Untitled project 2', 'Untitled project 3'])

  // List layout: rows, and it stays after leaving Home and coming back.
  await page.getByRole('button', { name: 'List', exact: true }).click()
  await expect(page.locator('.home-list')).toBeVisible()
  await page.getByRole('button', { name: 'Open Untitled project 2' }).click()
  await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
  await home(page).click()
  await expect(page.locator('.home-list')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Sort: Name' })).toBeVisible()
})
