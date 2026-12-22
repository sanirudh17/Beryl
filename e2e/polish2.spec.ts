// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The D-204 polish pass: automatic backups only when chosen (Never by default) and no Backups
 * button on the home screen; Settings in the command palette, every section and the backup
 * choice. Screens in the four appearances with SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '20-polish-2'
const palette = (page: Page) => page.getByRole('dialog', { name: 'Command palette' })

async function open(page: Page, query = '') {
  await page.goto(`/${query ? `?${query}` : ''}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}

async function search(page: Page, text: string) {
  await page.keyboard.press('Control+k')
  await palette(page).getByRole('combobox').fill(text)
}

test('automatic backups are off by default, and Backups is not on the home screen', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: 'All projects' }).click()
  await expect(page.getByRole('button', { name: 'New project' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Backups', exact: true })).toHaveCount(0)
  await search(page, 'Projects and backups')
  await page.keyboard.press('Enter')
  const settings = page.getByRole('dialog', { name: /Settings/ })
  const auto = settings.getByRole('radiogroup', { name: 'Automatic backups' })
  await expect(auto.getByRole('radio', { checked: true })).toHaveText('Never')
  // Open backups… closes Settings and shows the list.
  await settings.getByRole('button', { name: 'Open backups…' }).click()
  await expect(page.getByRole('dialog', { name: 'Backups' })).toBeVisible()
  await expect(settings).toHaveCount(0)
})

test('the minimap stays on screen while it is switched on, not only while the canvas moves', async ({ page }) => {
  await open(page)
  const map = page.getByLabel(/^Minimap/)
  await expect(map).toBeVisible()
  // Well past the old fade-out (0.7 s) with nothing moving.
  await page.waitForTimeout(1500)
  const opacity = await map.evaluate((el) => {
    let n: Element | null = el
    let o = 1
    while (n) {
      o *= Number(getComputedStyle(n).opacity)
      n = n.parentElement
    }
    return o
  })
  expect(opacity).toBe(1)
})

test('the zoom menu leads with Zoom to fit and Zoom to selection, as Doop and Straye do', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: /^Zoom \d+%$/ }).click()
  const items = page.getByRole('menuitem')
  await expect(items.nth(0)).toContainText('Zoom to fit')
  await expect(items.nth(1)).toContainText('Zoom to selection')
  await items.nth(0).click()
  await expect(page.getByRole('menu')).toHaveCount(0)
})

test('the projects header: title on the left and actions on the grid edges; the sidebar leads with New project and search (D-221, D-231)', async ({
  page,
}) => {
  await open(page)
  await page.getByRole('button', { name: 'All projects' }).click()
  await page.getByRole('button', { name: /New project/ }).click()
  await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
  await page.getByRole('button', { name: 'All projects' }).click()
  // D-231: the sidebar leads with New project and search; the header does not repeat them.
  const side = page.getByRole('complementary', { name: 'Project views' })
  await expect(side.getByRole('button', { name: /New project/ })).toBeVisible()
  await expect(side.getByRole('textbox', { name: 'Search projects' })).toBeVisible()
  const header = page.locator('.home-main > header')
  await expect(header.getByRole('button', { name: 'New project' })).toHaveCount(0)
  await expect(header.getByRole('textbox', { name: 'Search projects' })).toHaveCount(0)
  // Measured once Home has finished arriving (it rises in), so boxes are final.
  const offsets = async () => {
    const title = await page.getByRole('heading', { name: /^(All projects|Good \w+)$/, level: 1 }).boundingBox()
    const action = await page.getByRole('button', { name: 'New folder' }).boundingBox()
    const grid = await page.getByRole('region', { name: 'Projects' }).getByRole('list').boundingBox()
    if (!title || !action || !grid) return null
    return {
      // The title starts on the grid's left edge (its text, past the hover pad)…
      leftEdge: Math.abs(title.x + 6 - grid.x) < 2,
      // …and the header's main action ends on the grid's right edge.
      rightEdge: Math.abs(action.x + action.width - (grid.x + grid.width)) < 2,
    }
  }
  await expect.poll(offsets).toEqual({ leftEdge: true, rightEdge: true })
})

test('the palette lists every Settings section and sets automatic backups', async ({ page }) => {
  await open(page)
  await search(page, 'settings')
  const options = palette(page).getByRole('option')
  for (const name of [
    'Settings: Appearance',
    'Settings: Agents',
    'Settings: Library',
    'Settings: Projects and backups',
  ])
    await expect(options.filter({ hasText: name })).toHaveCount(1)
  await palette(page).getByRole('combobox').fill('Automatic backups: Weekly')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Control+,')
  const settings = page.getByRole('dialog', { name: /Settings/ })
  await settings.getByRole('button', { name: 'Projects' }).click()
  await expect(
    settings.getByRole('radiogroup', { name: 'Automatic backups' }).getByRole('radio', { checked: true }),
  ).toHaveText('Weekly')
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`screen: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS)
    await open(page, `theme=${theme}&material=${material}`)
    await search(page, 'settings')
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/palette-settings-${theme}-${material}.png` })
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'All projects' }).click()
    await page.getByRole('button', { name: 'New project' }).click()
    await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
    await page.getByRole('button', { name: 'All projects' }).click()
    await page.waitForTimeout(400)
    await page.screenshot({ path: `docs/screens/${STEP}/home-${theme}-${material}.png` })
    const card = page.getByRole('button', { name: 'Open Untitled project', exact: true })
    await card.hover()
    await page.getByRole('button', { name: 'More for Untitled project', exact: true }).click()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/card-menu-${theme}-${material}.png` })
    await page.getByRole('menuitem', { name: /Delete project/ }).click()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/delete-${theme}-${material}.png` })
    await page.getByRole('alertdialog').getByRole('button', { name: 'Cancel' }).click()
    await page.keyboard.press('Control+,')
    await page
      .getByRole('dialog', { name: /Settings/ })
      .getByRole('button', { name: 'Projects' })
      .click()
    await page.waitForTimeout(400)
    await page.screenshot({ path: `docs/screens/${STEP}/settings-backups-${theme}-${material}.png` })
  })
}
