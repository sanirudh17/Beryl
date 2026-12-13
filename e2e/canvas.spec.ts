// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 3: the canvas against the browser preview's sample page (two frames, "Home — Desktop" at
 * the origin and "Today — Mobile" beside it). Screens go to docs/screens/03-canvas/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '03-canvas'

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  // Let the frames lay out and report their rects.
  await page.waitForTimeout(600)
}

/** Screen point of a world point, read from the canvas transform. */
async function toScreen(page: Page, x: number, y: number) {
  return page.evaluate(
    ([wx, wy]) => {
      const world = document.querySelector<HTMLElement>('.canvas-world')
      const canvas = document.querySelector<HTMLElement>('[aria-label="Canvas"]')
      if (!world || !canvas) throw new Error('no canvas')
      const m = new DOMMatrix(getComputedStyle(world).transform)
      const r = canvas.getBoundingClientRect()
      return { x: r.left + m.e + (wx as number) * m.a, y: r.top + m.f + (wy as number) * m.a }
    },
    [x, y],
  )
}

const layer = (page: Page, name: string | RegExp) => page.getByRole('treeitem', { name })

test('clicking picks the frame child, then deeper on double-click; layers follow', async ({ page }) => {
  await open(page)
  const p = await toScreen(page, 200, 300)
  // Hero only lays its content out, so the click lands on the heading under the pointer.
  await page.mouse.click(p.x, p.y)
  await expect(layer(page, /^Know the water/)).toHaveAttribute('aria-selected', 'true')
  await page.mouse.dblclick(p.x, p.y)
  await expect(layer(page, /^Know the water/)).toHaveAttribute('aria-selected', 'true')
  await page.waitForTimeout(150)
  // Double-clicking a text starts editing; Escape ends it and gives the keyboard back.
  await page.keyboard.press('Escape')
  await page.waitForTimeout(150)
  await page.keyboard.press('Shift+Enter')
  await expect(layer(page, /^Hero/)).toHaveAttribute('aria-selected', 'true')
  if (process.env.SCREENS) {
    for (const theme of ['light', 'dark'] as const) {
      for (const material of ['solid', 'glass'] as const) {
        await page.evaluate(
          ([t, m]) => {
            // Through the app's settings, so every part of the chrome follows.
            type S = { theme: string; material: string }
            const w = window as unknown as {
              __beryl: { useSettings: { getState: () => { update: (fn: (s: S) => S) => void } } }
            }
            w.__beryl.useSettings.getState().update((s) => ({ ...s, theme: t as string, material: m as string }))
          },
          [theme, material],
        )
        await page.waitForTimeout(450)
        await page.screenshot({ path: `docs/screens/${STEP}/canvas-${theme}-${material}.png` })
      }
    }
  }
})

test('the frame tool draws a frame, and undo removes it', async ({ page }) => {
  await open(page)
  const before = await page.getByRole('treeitem').count()
  await page.keyboard.press('f')
  const a = await toScreen(page, 0, 900)
  const b = await toScreen(page, 400, 1200)
  await page.mouse.move(a.x, a.y)
  await page.mouse.down()
  await page.mouse.move(b.x, b.y, { steps: 6 })
  await page.mouse.up()
  await expect(layer(page, /^Frame 3/)).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByLabel('W', { exact: true })).toHaveValue('400')
  await page.keyboard.press('Control+z')
  await expect(page.getByRole('treeitem')).toHaveCount(before)
})

test('dragging a frame by its name moves it in one step', async ({ page }) => {
  await open(page)
  const label = page.locator('.frame-label', { hasText: 'Today — Mobile' })
  const box = await label.boundingBox()
  if (!box) throw new Error('no label')
  await page.mouse.move(box.x + 10, box.y + 8)
  await page.mouse.down()
  await page.mouse.move(box.x + 60, box.y + 58, { steps: 8 })
  await page.mouse.up()
  const x = Number(await page.getByLabel('X', { exact: true }).inputValue())
  expect(x).toBeGreaterThan(1360)
  await page.keyboard.press('Control+z')
  await expect(page.getByLabel('X', { exact: true })).toHaveValue('1360')
})

test('inline text editing writes the text back', async ({ page }) => {
  await open(page)
  const p = await toScreen(page, 200, 300)
  await page.mouse.click(p.x, p.y)
  await page.mouse.dblclick(p.x, p.y)
  await expect(layer(page, /^Know the water/)).toHaveAttribute('aria-selected', 'true')
  await page.waitForTimeout(150)
  await page.keyboard.type('Read the tide')
  await page.keyboard.press('Escape')
  await expect(layer(page, /^Read the tide/)).toBeVisible()
})

test('the inspector edits styles, and Delete removes the selection', async ({ page }) => {
  await open(page)
  await layer(page, /^Stations/).click()
  const opacity = page.getByLabel('Opacity', { exact: true })
  await opacity.fill('0.5')
  await opacity.press('Enter')
  // The written declaration shows in the folded Styles list.
  await page.getByRole('button', { name: /^Styles/ }).click()
  await expect(page.getByLabel('opacity', { exact: true })).toHaveValue('0.5')
  await page.keyboard.press('Delete')
  await expect(layer(page, /^Stations/)).toHaveCount(0)
  await page.keyboard.press('Control+z')
  await expect(layer(page, /^Stations/)).toHaveCount(1)
})

test('the layers panel hides and locks layers', async ({ page }) => {
  await open(page)
  const nav = page.locator('iframe[title="Home — Desktop"]').first().contentFrame().locator('header').first()
  const row = layer(page, /^Nav/)
  await row.hover()
  await row.getByRole('button', { name: 'Hide' }).click()
  await expect(row.getByRole('button', { name: 'Show' })).toBeVisible()
  await expect(nav).toBeHidden()
  await row.getByRole('button', { name: 'Show' }).click()
  await expect(nav).toBeVisible()
  // A locked layer stays put: clicking it on the canvas never selects it; unlocked, it does.
  await row.getByRole('button', { name: 'Lock' }).click()
  await expect(row.getByRole('button', { name: 'Unlock' })).toBeVisible()
  const box = await nav.boundingBox()
  if (!box) throw new Error('no nav box')
  const pick = async () => {
    await page.locator('.frame-label', { hasText: 'Home — Desktop' }).click()
    await page.mouse.click(box.x + 12, box.y + box.height / 2)
  }
  await pick()
  await expect(row).toHaveAttribute('aria-selected', 'false')
  await row.hover()
  await row.getByRole('button', { name: 'Unlock' }).click()
  await pick()
  await expect(row).toHaveAttribute('aria-selected', 'true')
})

test('text align and font apply to the selected text', async ({ page }) => {
  await open(page)
  await layer(page, 'Hero').getByRole('button', { name: 'Expand' }).click()
  await layer(page, /^Know the water/).click()
  await page.getByRole('radiogroup', { name: 'Align' }).getByRole('radio', { name: 'Center' }).click()
  await page.getByRole('button', { name: /^Styles/ }).click()
  await expect(page.getByLabel('text-align', { exact: true })).toHaveValue('center')
  await page.getByRole('button', { name: /^Font:/ }).click()
  await page.getByRole('button', { name: 'Fraunces' }).click()
  await expect(page.getByRole('button', { name: 'Font: Fraunces' })).toBeVisible()
})

test('with a frame selected, clicking inside it selects its child', async ({ page }) => {
  await open(page)
  await page.locator('.frame-label', { hasText: 'Home — Desktop' }).click()
  await expect(layer(page, 'Home — Desktop')).toHaveAttribute('aria-selected', 'true')
  const p = await toScreen(page, 200, 300)
  await page.mouse.click(p.x, p.y)
  await expect(layer(page, /^Know the water/)).toHaveAttribute('aria-selected', 'true')
})

test('Ctrl+C then Ctrl+V pastes a copy after the layer; Ctrl+X cuts', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await open(page)
  await layer(page, /^Stations/).click()
  await page.keyboard.press('Control+c')
  await page.keyboard.press('Control+v')
  await expect(layer(page, /^Stations/)).toHaveCount(2)
  await page.keyboard.press('Control+x')
  await expect(layer(page, /^Stations/)).toHaveCount(1)
  await page.keyboard.press('Control+z')
  await expect(layer(page, /^Stations/)).toHaveCount(2)
})

test('a click on text inside a layout-only wrapper selects the text directly', async ({ page }) => {
  await open(page)
  const p = await toScreen(page, 200, 300)
  await page.mouse.click(p.x, p.y)
  await expect(page.getByRole('treeitem', { selected: true })).toHaveCount(1)
  await expect(layer(page, /^Hero/)).not.toHaveAttribute('aria-selected', 'true')
  await expect(layer(page, /^Know the water/)).toHaveAttribute('aria-selected', 'true')
})

test('a second click on a selected card picks the layer inside it', async ({ page }) => {
  await open(page)
  // A card paints a fill, so it is a stop: the first click takes the card, the second its text.
  const p = await toScreen(page, 110, 620)
  await page.mouse.click(p.x, p.y)
  await expect(layer(page, /^Card/).first()).toHaveAttribute('aria-selected', 'true')
  await page.mouse.click(p.x, p.y)
  await expect(layer(page, /^Card/).first()).not.toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('treeitem', { selected: true })).toHaveCount(1)
})
