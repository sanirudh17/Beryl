// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The Pages panel (D-210): a page can be deleted from its row after a confirm in the row; the last
 * page has no bin.
 */

import { expect, test } from '@playwright/test'

test('a page is deleted after a confirm, and the last page stays', async ({ page }) => {
  await page.goto('/?theme=light')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.getByRole('tab', { name: 'Pages' }).click()
  await expect(page.getByRole('button', { name: 'Delete Page 1' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Add page' }).click()
  await expect(page.getByText('2 pages')).toBeVisible()

  await page.getByRole('button', { name: 'Delete Page 2' }).click()
  const confirm = page.getByRole('alertdialog', { name: 'Delete Page 2?' })
  await expect(confirm).toBeVisible()
  await confirm.getByRole('button', { name: 'Cancel' }).click()
  await expect(page.getByText('2 pages')).toBeVisible()

  await page.getByRole('button', { name: 'Delete Page 2' }).click()
  await page.getByRole('alertdialog', { name: 'Delete Page 2?' }).getByRole('button', { name: 'Delete' }).click()
  await expect(page.getByText('1 page', { exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Delete Page 1' })).toHaveCount(0)
})
