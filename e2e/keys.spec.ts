// SPDX-License-Identifier: AGPL-3.0-only
/** Hold Z to zoom, and shortcuts people change (D-251). Shots with SHOTS=<folder>. */

import AxeBuilder from '@axe-core/playwright'
import { expect, type Page, test } from '@playwright/test'

type W = {
  __beryl: {
    useUi: {
      getState: () => { zoom: number; panX: number; panY: number; tool: string; openSettings: (s: string) => void }
    }
  }
}
const ui = (page: Page) =>
  page.evaluate(() => {
    const { zoom, panX, panY, tool } = (window as unknown as W).__beryl.useUi.getState()
    return { zoom, panX, panY, tool }
  })
const shot = async (page: Page, name: string) => {
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}.png` })
}
async function open(page: Page, query = '') {
  await page.goto(`/${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}
async function settings(page: Page) {
  await page.evaluate(() => (window as unknown as W).__beryl.useUi.getState().openSettings('shortcuts'))
  await expect(page.locator('[data-shortcut="edit.duplicate"]')).toBeVisible()
}

test('hold Z: click zooms at the pointer, Alt click zooms out, a drag zooms to the area', async ({ page }) => {
  await open(page)
  const canvas = await page.getByRole('application', { name: 'Canvas' }).boundingBox()
  if (!canvas) throw new Error('no canvas')
  const [x, y] = [canvas.x + canvas.width / 2, canvas.y + canvas.height / 2]
  const under = async () => {
    const v = await ui(page)
    return { x: (x - canvas.x - v.panX) / v.zoom, y: (y - canvas.y - v.panY) / v.zoom }
  }
  const was = await ui(page)
  const point = await under()
  await page.keyboard.down('z')
  await expect(page.locator('[data-zoom-key]')).toBeVisible()
  // Holding Z alone says what to do next.
  await expect(page.locator('[data-zoom-hint]')).toContainText('Zoom inClick')
  await page.waitForTimeout(400)
  await shot(page, 'zoom-hint')
  // The wheel zooms and pans as ever while Z is held.
  await page.mouse.move(x, y)
  await page.mouse.wheel(0, 40)
  await expect.poll(async () => (await ui(page)).panY).not.toBe(was.panY)
  await page.mouse.wheel(0, -40)
  await expect.poll(async () => (await ui(page)).panY).toBeCloseTo(was.panY, 0)
  await page.mouse.click(x, y)
  expect((await ui(page)).zoom).toBeCloseTo(was.zoom * 2, 5)
  const after = await under()
  expect(Math.hypot(after.x - point.x, after.y - point.y)).toBeLessThan(0.5)
  await page.keyboard.down('Alt')
  await page.mouse.click(x, y)
  await page.keyboard.up('Alt')
  expect((await ui(page)).zoom).toBeCloseTo(was.zoom, 5)
  // Right-click zooms out too (where the touchpad lets it through), and opens no menu.
  await page.mouse.click(x, y, { button: 'right' })
  expect((await ui(page)).zoom).toBeCloseTo(was.zoom / 2, 5)
  await expect(page.locator('[data-layer-menu]')).toHaveCount(0)
  await page.keyboard.down('Shift')
  await page.mouse.click(x, y)
  await page.keyboard.up('Shift')
  expect((await ui(page)).zoom).toBeCloseTo(was.zoom / 4, 5)
  // The bar's own buttons work while Z is held.
  const bar = page.locator('[data-zoom-hint]')
  const z = (await ui(page)).zoom
  await bar.getByRole('button', { name: /Zoom out/ }).click()
  expect((await ui(page)).zoom).toBeLessThan(z)
  await bar.getByRole('button', { name: /Zoom in/ }).click()
  expect((await ui(page)).zoom).toBeCloseTo(z, 5)
  await page.mouse.click(x, y)
  await page.mouse.click(x, y)
  expect((await ui(page)).zoom).toBeCloseTo(was.zoom, 5)
  await page.mouse.move(x - 60, y - 40)
  await page.mouse.down()
  await page.mouse.move(x + 60, y + 40, { steps: 5 })
  await shot(page, 'zoom-area')
  // Letting go of Z first still finishes the drag.
  await page.keyboard.up('z')
  await page.mouse.up()
  const v = await ui(page)
  expect(v.zoom).toBeGreaterThan(was.zoom * 3)
  await expect(page.locator('[data-zoom-key]')).toHaveCount(0)
  // Nothing was selected on the way.
  await expect(page.getByRole('treeitem', { selected: true })).toHaveCount(0)
})

test('Ctrl + zooms one step', async ({ page }) => {
  await open(page)
  const was = (await ui(page)).zoom
  await page.keyboard.press('Control+=')
  expect((await ui(page)).zoom).toBeCloseTo(was * 1.25, 5)
})

for (const theme of ['light', 'dark'])
  test(`shortcuts can be changed, taken over and reset (${theme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: theme as 'light' | 'dark' })
    await open(page)
    await settings(page)
    const pen = page.locator('[data-shortcut="tool.pen"]')
    await pen.getByRole('button').last().click()
    await expect(pen.getByText('Press keys')).toBeVisible()
    await shot(page, `keys-listening-${theme}`)
    await page.keyboard.press('Escape')
    // Escape stops listening and leaves Settings open.
    await expect(pen.getByText('Press keys')).toHaveCount(0)
    await expect(pen).toBeVisible()
    await pen.getByRole('button').last().click()
    await page.keyboard.press('Control+c')
    await expect(pen.getByRole('status')).toHaveText('Ctrl C is always the same in Beryl')
    await pen.getByRole('button').last().click()
    await page.keyboard.press('v')
    await expect(pen.getByRole('status')).toContainText('V is Move')
    await shot(page, `keys-taken-${theme}`)
    const axe = await new AxeBuilder({ page }).include('[data-shortcut="tool.pen"]').analyze()
    expect(axe.violations).toEqual([])
    await pen.getByRole('button', { name: 'Use here instead' }).click()
    await expect(page.locator('[data-shortcut="tool.move"]')).toContainText('None')
    const palette = page.locator('[data-shortcut="view.palette"]')
    await palette.getByRole('button').last().click()
    await page.keyboard.press('Control+u')
    await shot(page, `keys-changed-${theme}`)
    await page.keyboard.press('Escape')
    await expect(pen).toHaveCount(0)

    await page.keyboard.press('v')
    expect((await ui(page)).tool).toBe('pen')
    await page.keyboard.press('Escape')
    await page.keyboard.press('Control+k')
    await expect(page.getByRole('dialog')).toHaveCount(0)
    await page.keyboard.press('Control+u')
    const box = page.getByRole('dialog').getByRole('combobox').or(page.getByRole('dialog').getByRole('textbox')).first()
    await expect(box).toBeVisible()
    // While typing, a letter is a letter.
    await box.fill('')
    await page.keyboard.type('v')
    await expect(box).toHaveValue('v')
    await page.keyboard.press('Escape')

    // Kept after a restart.
    await page.reload()
    await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
    await settings(page)
    await page.getByRole('button', { name: 'Reset all' }).click()
    await expect(page.locator('[data-shortcut="tool.move"]')).toContainText('V')
    await expect(page.getByRole('button', { name: 'Reset all' })).toHaveCount(0)
  })
