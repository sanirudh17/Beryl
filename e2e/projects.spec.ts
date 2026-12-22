// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 4: the home screen, the project switcher, tabs across projects and version history,
 * against the browser preview. Screens go to docs/screens/04-projects/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '04-projects'
const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

async function shot(page: Page, name: string) {
  if (!process.env.SCREENS) return
  // Let entrances (cards moving between sections) finish.
  await page.waitForTimeout(500)
  await page.screenshot({ path: `docs/screens/${STEP}/${name}` })
}

const tabs = (page: Page) => page.getByRole('tablist', { name: 'Open files' }).getByRole('tab')

test('home lists projects; a new project opens in a tab; home comes back from the title bar', async ({ page }) => {
  await page.goto('/?home=1')
  await expect(page.getByRole('heading', { name: /^(All projects|Good \w+)$/, level: 1 })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Open Untitled project' })).toBeVisible()
  await expect(tabs(page)).toHaveCount(0)

  await page.getByRole('button', { name: 'New project' }).first().click()
  await expect(tabs(page)).toHaveCount(1)
  await expect(page.getByRole('treeitem')).toHaveCount(0)

  await page.getByRole('button', { name: 'All projects' }).click()
  await expect(page.getByRole('button', { name: 'Open Untitled project 2' })).toBeVisible()
  await page.getByRole('button', { name: 'Open Untitled project', exact: true }).click()
  await expect(tabs(page)).toHaveCount(2)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  // Tabs from two projects name their project.
  await expect(tabs(page).nth(1)).toContainText('Untitled project / Page 1')
})

test('pinning moves a project into Pinned; search filters', async ({ page }) => {
  await page.goto('/?home=1')
  await page.getByRole('button', { name: 'New project' }).first().click()
  await page.getByRole('button', { name: 'All projects' }).click()
  await page.getByRole('button', { name: 'Open Untitled project 2' }).hover()
  await page.getByRole('button', { name: 'Pin Untitled project 2' }).click()
  const pinned = page.getByRole('region', { name: 'Pinned' })
  await expect(pinned.getByRole('button', { name: 'Open Untitled project 2' })).toBeVisible()
  await page.getByRole('textbox', { name: 'Search projects' }).fill('zzz')
  await expect(page.getByText('No project or folder matches “zzz”.')).toBeVisible()
})

test('Ctrl+P switches projects', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.keyboard.press('Control+p')
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('button', { name: /Untitled project/ })).toBeVisible()
  await dialog.getByRole('button', { name: 'New project' }).click()
  await expect(tabs(page)).toHaveCount(2)
  await page.keyboard.press('Control+p')
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /^Untitled project 1 tab/ })
    .click()
  await expect(tabs(page).nth(0)).toHaveAttribute('aria-selected', 'true')
})

test('version history saves a named version and restores it', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.getByRole('button', { name: /Version history/ }).click()
  await page.getByRole('button', { name: 'Save version' }).click()
  await page.getByRole('textbox', { name: 'Version name' }).fill('Before cleanup')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('list', { name: 'Versions' }).getByText('Before cleanup')).toBeVisible()
  await page.keyboard.press('Escape')

  await page.getByRole('treeitem', { name: /Today — Mobile/ }).click()
  await page.keyboard.press('Delete')
  await expect(page.getByRole('treeitem', { name: /Today — Mobile/ })).toHaveCount(0)

  await page.getByRole('button', { name: /Version history/ }).click()
  await page.getByRole('button', { name: /^Restore Before cleanup/ }).click()
  await page.getByRole('button', { name: 'Restore', exact: true }).click()
  await expect(page.getByRole('treeitem', { name: /Today — Mobile/ })).toBeVisible()
  await expect(page.getByRole('dialog', { name: 'Version history' })).toHaveCount(0)
  // The state before the restore was kept as its own version.
  await page.getByRole('button', { name: /Version history/ }).click()
  await expect(page.getByText('Before restoring “Before cleanup”')).toBeVisible()
})

test('screens: home, switcher and version history in all four appearances', async ({ page }) => {
  test.skip(!process.env.SCREENS, 'screenshots only')
  for (const [theme, material] of COMBOS) {
    await page.goto(`/?home=1&theme=${theme}&material=${material}`)
    await page.getByRole('button', { name: 'New project' }).first().click()
    await page.getByRole('button', { name: 'All projects' }).click()
    await page.getByRole('button', { name: 'Open Untitled project 2' }).hover()
    await page.getByRole('button', { name: 'Pin Untitled project 2' }).click()
    await page.mouse.move(5, 300)
    await shot(page, `home-${theme}-${material}.png`)
    await page.getByRole('button', { name: 'Open Untitled project', exact: true }).click()
    await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
    await page.keyboard.press('Control+p')
    await page.waitForTimeout(250)
    await shot(page, `switcher-${theme}-${material}.png`)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: /Version history/ }).click()
    await page.getByRole('button', { name: 'Save version' }).click()
    await page.getByRole('textbox', { name: 'Version name' }).fill('Hero, first pass')
    await page.keyboard.press('Enter')
    await page.waitForTimeout(250)
    await shot(page, `versions-${theme}-${material}.png`)
  }
})
