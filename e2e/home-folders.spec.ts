// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Folders on the home screen (D-195): make and name one, file projects by dragging (pointer
 * events) or from a card's menu, a project dropped on another makes a folder of the two, the
 * crumb takes a project out, deleting a folder keeps its projects, and search names the folder.
 */

import { expect, type Locator, type Page, test } from '@playwright/test'

const home = (page: Page) => page.getByRole('button', { name: 'All projects' })
const card = (page: Page, name: string) => page.getByRole('button', { name: `Open ${name}`, exact: true })
const folderCard = (page: Page, name: string) => page.getByRole('button', { name: new RegExp(`^Open folder ${name},`) })

/** Three projects, then the home screen. */
async function threeProjects(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  for (let i = 0; i < 2; i++) {
    await home(page).click()
    await page.getByRole('button', { name: 'New project' }).click()
    await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
  }
  await home(page).click()
  await expect(card(page, 'Untitled project 3')).toBeVisible()
}

async function dragTo(page: Page, from: Locator, to: Locator) {
  const a = await from.boundingBox()
  const b = await to.boundingBox()
  if (!a || !b) throw new Error('not visible')
  await page.mouse.move(a.x + a.width / 2, a.y + a.height / 3)
  await page.mouse.down()
  const steps = 12
  for (let i = 1; i <= steps; i++)
    await page.mouse.move(
      a.x + a.width / 2 + ((b.x + b.width / 2 - (a.x + a.width / 2)) * i) / steps,
      a.y + a.height / 3 + ((b.y + b.height / 3 - (a.y + a.height / 3)) * i) / steps,
    )
  await page.mouse.up()
}

async function newFolder(page: Page, name: string) {
  await page.getByRole('button', { name: 'New folder' }).click()
  const field = page.getByRole('textbox', { name: 'Folder name' })
  await expect(field).toBeFocused()
  await field.fill(name)
  await field.press('Enter')
  await expect(folderCard(page, name)).toBeVisible()
}

test('a new folder is named in place, and a project dragged onto it is filed there', async ({ page }) => {
  await threeProjects(page)
  await newFolder(page, 'Marketing')
  await expect(folderCard(page, 'Marketing')).toContainText('Empty')
  await dragTo(page, card(page, 'Untitled project 2'), folderCard(page, 'Marketing'))
  await expect(folderCard(page, 'Marketing')).toContainText('1 project')
  // Filed: no longer loose on the home screen, and inside the folder.
  await expect(card(page, 'Untitled project 2')).toHaveCount(0)
  await folderCard(page, 'Marketing').click()
  await expect(page.getByRole('navigation', { name: 'Breadcrumb' })).toContainText('Marketing')
  await expect(card(page, 'Untitled project 2')).toBeVisible()
  // The drag did not open the project.
  await expect(page.getByRole('heading', { name: 'Marketing' })).toBeVisible()
  // Onto the crumb: out of the folder.
  await dragTo(
    page,
    card(page, 'Untitled project 2'),
    page.getByRole('navigation', { name: 'Breadcrumb' }).getByRole('button', { name: 'Projects' }),
  )
  await expect(page.getByText('This folder is empty')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('heading', { name: /^(All projects|Good \w+)$/, level: 1 })).toBeVisible()
  await expect(card(page, 'Untitled project 2')).toBeVisible()
})

test('a project dropped on another makes a folder of the two, named in place', async ({ page }) => {
  await threeProjects(page)
  await dragTo(page, card(page, 'Untitled project 3'), card(page, 'Untitled project 2'))
  const field = page.getByRole('textbox', { name: 'Folder name' })
  await expect(field).toBeFocused()
  await field.fill('Explorations')
  await field.press('Enter')
  await expect(folderCard(page, 'Explorations')).toContainText('2 projects')
  await expect(card(page, 'Untitled project 3')).toHaveCount(0)
  await expect(card(page, 'Untitled project')).toBeVisible()
})

test('the card menu files a project, and deleting a folder keeps its projects', async ({ page }) => {
  await threeProjects(page)
  await newFolder(page, 'Client')
  await card(page, 'Untitled project').hover()
  await page.getByRole('button', { name: 'More for Untitled project', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Client' }).click()
  await expect(folderCard(page, 'Client')).toContainText('1 project')
  // Search finds it and names its folder.
  await page.getByRole('textbox', { name: 'Search projects' }).fill('untitled project')
  await expect(page.getByRole('region', { name: 'Projects' })).toContainText('Client · Opened')
  await page.getByRole('textbox', { name: 'Search projects' }).fill('')
  // Delete the folder from its menu (a right-click opens it too).
  await folderCard(page, 'Client').click({ button: 'right' })
  await expect(page.getByRole('menuitem', { name: /Delete folder/ })).toContainText('Its projects are kept')
  await page.getByRole('menuitem', { name: /Delete folder/ }).click()
  await expect(folderCard(page, 'Client')).toHaveCount(0)
  await expect(card(page, 'Untitled project')).toBeVisible()
})

test('F2 renames a folder', async ({ page }) => {
  await threeProjects(page)
  await newFolder(page, 'Drafts')
  await folderCard(page, 'Drafts').focus()
  await page.keyboard.press('F2')
  const field = page.getByRole('textbox', { name: 'Folder name' })
  await field.fill('Archive')
  await field.press('Enter')
  await expect(folderCard(page, 'Archive')).toBeVisible()
})

test('card menus fit their notes inside the popup', async ({ page }) => {
  await threeProjects(page)
  await card(page, 'Untitled project').hover()
  await page.getByRole('button', { name: 'More for Untitled project', exact: true }).click()
  const menu = page.getByRole('menu')
  const row = page.getByRole('menuitem', { name: /Remove from this list/ })
  await expect(row).toContainText('The folder stays on disk')
  const m = await menu.boundingBox()
  const r = await row.boundingBox()
  if (!m || !r) throw new Error('menu not visible')
  // The row, and so its highlight, sits inside the popup's padding.
  expect(r.x).toBeGreaterThanOrEqual(m.x + 2)
  expect(r.x + r.width).toBeLessThanOrEqual(m.x + m.width - 2)
  const fits = await row.evaluate((el) =>
    [...el.querySelectorAll('span')].every((s) => s.scrollWidth <= s.clientWidth + 1),
  )
  expect(fits).toBe(true)
})

test('a card with a picture drags too (the browser does not take the image)', async ({ page }) => {
  await threeProjects(page)
  await newFolder(page, 'Pictures')
  // Give one card a thumbnail, as projects in the app have.
  await page.evaluate(() => {
    type W = { getState: () => { recent: { name: string; thumb: string | null }[] }; setState: (p: object) => void }
    const w = (window as unknown as { __beryl: { useWorkspace: W } }).__beryl.useWorkspace
    const c = document.createElement('canvas')
    c.width = 160
    c.height = 100
    const g = c.getContext('2d')
    if (g) {
      g.fillStyle = '#123'
      g.fillRect(0, 0, 160, 100)
    }
    const thumb = c.toDataURL('image/png')
    w.setState({ recent: w.getState().recent.map((r) => ({ ...r, thumb })) })
  })
  await expect(card(page, 'Untitled project 2').locator('img')).toBeVisible()
  await dragTo(page, card(page, 'Untitled project 2').locator('img'), folderCard(page, 'Pictures'))
  await expect(folderCard(page, 'Pictures')).toContainText('1 project')
})

test('the sidebar lists the views and folders; a project dragged onto a folder row is filed; Archive puts it away (D-221)', async ({
  page,
}) => {
  await threeProjects(page)
  const side = page.getByRole('tablist', { name: 'Views' })
  await expect(side.getByRole('tab', { name: /All projects/ })).toHaveAttribute('aria-selected', 'true')
  await expect(side.getByRole('tab', { name: /All projects/ })).toContainText('3')
  await newFolder(page, 'Studio')
  const row = side.getByRole('tab', { name: /^Studio/ })
  await expect(row).toBeVisible()

  // Filing by dragging a card onto the folder's row in the sidebar.
  await dragTo(page, card(page, 'Untitled project 2'), row)
  await expect(row).toContainText('1')
  await row.click()
  await expect(page.getByRole('heading', { name: 'Studio' })).toBeVisible()
  await expect(row).toHaveAttribute('aria-selected', 'true')
  await expect(card(page, 'Untitled project 2')).toBeVisible()

  // Archive: out of every view but its own; taking it out brings it back.
  await side.getByRole('tab', { name: /All projects/ }).click()
  await card(page, 'Untitled project 3').hover()
  await page.getByRole('button', { name: 'More for Untitled project 3', exact: true }).click()
  await page.getByRole('menuitem', { name: /^Archive/ }).click()
  await expect(card(page, 'Untitled project 3')).toHaveCount(0)
  await expect(side.getByRole('tab', { name: /All projects/ })).toContainText('2')
  await side.getByRole('tab', { name: /^Archive/ }).click()
  await expect(page.getByRole('heading', { name: 'Archive', level: 1 })).toBeVisible()
  await expect(card(page, 'Untitled project 3')).toBeVisible()
  await card(page, 'Untitled project 3').hover()
  await page.getByRole('button', { name: 'More for Untitled project 3', exact: true }).click()
  await page.getByRole('menuitem', { name: /Take out of Archive/ }).click()
  await expect(page.getByText('The Archive is empty')).toBeVisible()
  await side.getByRole('tab', { name: /^Recent/ }).click()
  await expect(card(page, 'Untitled project 3')).toBeVisible()
})
