// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The minimap after OpenPencil's (D-207): it takes the frames' shape, sits on the page's colour,
 * only grows while the view moves and fits again once the view is still; wheel zooms at the
 * pointer, double-click fits, right-click hides it. Screens in the four appearances with SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '21-minimap'

async function open(page: Page, query = '') {
  await page.goto(`/${query ? `?${query}` : ''}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}

const map = (page: Page) => page.getByLabel(/^Minimap/)
const zoomLabel = (page: Page) => page.getByRole('button', { name: /^Zoom \d+%$/ }).getAttribute('aria-label')

test('the map takes the frames’ shape and sits on the page’s colour', async ({ page }) => {
  await open(page)
  const box = await map(page).boundingBox()
  if (!box) throw new Error('no minimap')
  // Never larger than 160 × 120, never thinner than 56, and shaped like the content, not fixed.
  expect(box.width).toBeLessThanOrEqual(160.5)
  expect(box.height).toBeLessThanOrEqual(100.5)
  // Always landscape.
  expect(box.width).toBeGreaterThan(box.height)
  expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(55.5)
  const colours = await map(page).evaluate((m) => ({
    map: getComputedStyle(m).backgroundColor,
    page: getComputedStyle(document.documentElement).getPropertyValue('--canvas-page').trim(),
  }))
  const probe = await page.evaluate((c) => {
    const d = document.createElement('div')
    d.style.background = c
    document.body.append(d)
    const v = getComputedStyle(d).backgroundColor
    d.remove()
    return v
  }, colours.page)
  expect(colours.map).toBe(probe)
})

test('the map eases to a new view instead of jumping, and F fits the frames again', async ({ page }) => {
  await open(page)
  const frames = () =>
    map(page).evaluate((m) => {
      // The share of the map the frames' pictures take: it shrinks as the view is taken in.
      const c = m.querySelector('canvas') as HTMLCanvasElement
      const g = c.getContext('2d') as CanvasRenderingContext2D
      const d = g.getImageData(0, 0, c.width, c.height).data
      let n = 0
      for (let i = 3; i < d.length; i += 4) if ((d[i] ?? 0) > 0) n++
      return n
    })
  // Wait for the map's first drawing, then for it to be settled: the frames' pictures arrive on
  // their own time, so under load the count keeps changing for a while after the first drawing.
  await expect.poll(frames).toBeGreaterThan(0)
  let before = await frames()
  await expect
    .poll(
      async () => {
        await page.waitForTimeout(250)
        const now = await frames()
        const still = now === before
        before = now
        return still
      },
      { timeout: 15_000 },
    )
    .toBe(true)
  // Record the map on every animation frame in the page itself, so a slow round trip from the
  // test can't step over the frames in between.
  await map(page).evaluate((m) => {
    const c = m.querySelector('canvas') as HTMLCanvasElement
    const g = c.getContext('2d') as CanvasRenderingContext2D
    const seen: number[] = []
    ;(window as unknown as { __mapSeen: number[] }).__mapSeen = seen
    const end = performance.now() + 4000
    const read = () => {
      const d = g.getImageData(0, 0, c.width, c.height).data
      let n = 0
      for (let i = 3; i < d.length; i += 4) if ((d[i] ?? 0) > 0) n++
      seen.push(n)
      if (performance.now() < end) requestAnimationFrame(read)
    }
    requestAnimationFrame(read)
  })
  // Zoom far out in one step: the map takes the view in over several frames, not at once.
  await page.getByRole('button', { name: /^Zoom \d+%$/ }).click()
  await page.getByRole('menuitem', { name: '25%' }).click()
  // Settled again at the new view.
  let after = await frames()
  await expect
    .poll(
      async () => {
        await page.waitForTimeout(250)
        const now = await frames()
        const still = now === after && now < before
        after = now
        return still
      },
      { timeout: 15_000 },
    )
    .toBe(true)
  const samples = await page.evaluate(() => (window as unknown as { __mapSeen: number[] }).__mapSeen)
  expect(after).toBeLessThan(before)
  // Some frame lies strictly between the start and the end: it moved there gradually.
  expect(samples.some((v) => v < before && v > after)).toBe(true)
  // Off the frames, the rectangle stays on the map.
  const view = await map(page).evaluate((m) => {
    const v = (m.querySelector('.minimap-view') as HTMLElement).getBoundingClientRect()
    const b = m.getBoundingClientRect()
    return { left: v.left - b.left, right: b.right - v.right }
  })
  expect(view.left).toBeGreaterThanOrEqual(0)
  expect(view.right).toBeGreaterThanOrEqual(0)
  // F fits the frames: the zoom changes.
  const z = await zoomLabel(page)
  await page
    .locator('body')
    .click({ position: { x: 5, y: 400 } })
    .catch(() => {})
  await page.keyboard.press('f')
  await expect.poll(() => zoomLabel(page)).not.toBe(z)
})

test('zoomed far out, the map shows no selection frame; zoomed in, the view is a window', async ({ page }) => {
  await open(page)
  const view = page.locator('.minimap-view')
  await page.keyboard.press('Control+0')
  await expect(view).not.toHaveAttribute('data-covers')
  for (let i = 0; i < 16; i++) await page.keyboard.press('Control+-')
  await expect(view).toHaveAttribute('data-covers')
  await expect.poll(() => view.evaluate((v) => getComputedStyle(v).boxShadow)).toBe('none')
})

test('Shift 1 still fits, matched by its physical key whatever the keyboard layout', async ({ page }) => {
  await open(page)
  await page.keyboard.press('Control+0')
  await expect.poll(() => zoomLabel(page)).toBe('Zoom 100%')
  const z0 = await zoomLabel(page)
  await page.keyboard.press('Shift+Digit1')
  await expect.poll(() => zoomLabel(page)).not.toBe(z0)
})

test('wheel on the map zooms, double-click fits', async ({ page }) => {
  await open(page)
  const box = await map(page).boundingBox()
  if (!box) throw new Error('no minimap')
  const z0 = await zoomLabel(page)
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.wheel(0, -240)
  await expect.poll(() => zoomLabel(page)).not.toBe(z0)
  const z1 = await zoomLabel(page)
  await map(page).dblclick()
  await expect.poll(() => zoomLabel(page)).not.toBe(z1)
})

test('right-click on the map offers Hide minimap, and the bottom bar brings it back', async ({ page }) => {
  await open(page)
  await map(page).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Hide minimap' }).click()
  await expect(map(page)).toHaveCount(0)
  await page.getByRole('button', { name: 'Show minimap' }).click()
  await expect(map(page)).toBeVisible()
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
    await page.waitForTimeout(900)
    const box = await map(page).boundingBox()
    if (!box) throw new Error('no minimap')
    const clip = { x: box.x - 300, y: box.y - 140, width: box.width + 318, height: box.height + 200 }
    await page.screenshot({ path: `docs/screens/${STEP}/minimap-${theme}-${material}.png`, clip })
    await map(page).click({ button: 'right' })
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/minimap-menu-${theme}-${material}.png`, clip })
  })
}
