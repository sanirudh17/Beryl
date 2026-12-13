// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Backups (D-202): Back up now from a card's menu, Delete project asks first and keeps a backup,
 * the deleted project comes back from Backups, and a backup of a project that still exists
 * restores as a copy. Screens in the four appearances with SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '18-backups'
const home = (page: Page) => page.getByRole('button', { name: 'All projects' })
const card = (page: Page, name: string) => page.getByRole('button', { name: `Open ${name}`, exact: true })

/** Two projects, then the home screen. */
async function twoProjects(page: Page, query = '') {
  await page.goto(`/${query ? `?${query}` : ''}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await home(page).click()
  await page.getByRole('button', { name: 'New project' }).click()
  await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
  await home(page).click()
  await expect(card(page, 'Untitled project 2')).toBeVisible()
}

/** Backups live in Settings › Projects and the palette now, not on the home screen (D-204). */
async function openBackups(page: Page) {
  await page.keyboard.press('Control+k')
  await page.getByRole('dialog', { name: 'Command palette' }).getByRole('combobox').fill('Backups')
  await page.keyboard.press('Enter')
}

async function menu(page: Page, name: string) {
  await card(page, name).hover()
  await page.getByRole('button', { name: `More for ${name}`, exact: true }).click()
}

test('a deleted project is backed up first and comes back from Backups', async ({ page }) => {
  await twoProjects(page)
  await menu(page, 'Untitled project 2')
  await expect(page.getByRole('menuitem', { name: /Delete project/ })).toContainText('Backed up first')
  await page.getByRole('menuitem', { name: /Delete project/ }).click()

  const ask = page.getByRole('alertdialog')
  await expect(ask).toContainText('Delete Untitled project 2?')
  await ask.getByRole('button', { name: 'Cancel' }).click()
  await expect(card(page, 'Untitled project 2')).toBeVisible()

  await menu(page, 'Untitled project 2')
  await page.getByRole('menuitem', { name: /Delete project/ }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Delete project' }).click()
  await expect(card(page, 'Untitled project 2')).toHaveCount(0)
  await expect(page.getByText(/Restore it from Settings › Projects › Backups/)).toBeVisible()

  await openBackups(page)
  const d = page.getByRole('dialog', { name: 'Backups' })
  const gone = d.getByRole('region', { name: 'Deleted projects' })
  await expect(gone).toContainText('Untitled project 2')
  await gone.getByRole('button', { name: /^Restore Untitled project 2/ }).click()
  await expect(d).toHaveCount(0)
  // It opens in a tab, and is back on the home screen.
  await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
  await home(page).click()
  await expect(card(page, 'Untitled project 2')).toBeVisible()
  await openBackups(page)
  await expect(page.getByRole('dialog', { name: 'Backups' }).getByText('No backups yet')).toBeVisible()
})

test('Back up now, then restoring it while the project exists makes a copy', async ({ page }) => {
  await twoProjects(page)
  await menu(page, 'Untitled project')
  await page.getByRole('menuitem', { name: /Back up now/ }).click()
  await expect(page.getByText(/Backed up Untitled project ·/)).toBeVisible()

  await openBackups(page)
  const d = page.getByRole('dialog', { name: 'Backups' })
  const row = d.getByRole('region', { name: 'Untitled project' })
  await expect(row).toContainText('Saved ·')
  await row.getByRole('button', { name: /^Restore Untitled project/ }).click()
  await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
  await home(page).click()
  await expect(card(page, 'Untitled project (restored)')).toBeVisible()
  await expect(card(page, 'Untitled project')).toBeVisible()

  // A saved backup can be deleted for good, after a second click.
  await openBackups(page)
  await d.getByRole('button', { name: /Delete the backup of Untitled project forever/ }).click()
  await d.getByRole('button', { name: 'Delete forever' }).click()
  await expect(d.getByText('No backups yet')).toBeVisible()
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`screen: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS)
    await twoProjects(page, `theme=${theme}&material=${material}`)
    await menu(page, 'Untitled project')
    await page.getByRole('menuitem', { name: /Back up now/ }).click()
    await menu(page, 'Untitled project 2')
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/backups-menu-${theme}-${material}.png` })
    await page.getByRole('menuitem', { name: /Delete project/ }).click()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/backups-delete-${theme}-${material}.png` })
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete project' }).click()
    await openBackups(page)
    await page.waitForTimeout(400)
    await page.screenshot({ path: `docs/screens/${STEP}/backups-list-${theme}-${material}.png` })
  })
}
