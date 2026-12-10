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

/** The active tab's highlight (or, while tabs settle, its own) and the active tab's box. */
async function highlightOnActive(page: Page) {
  return page.evaluate(() => {
    const active = document.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')
    const pill = document.querySelector<HTMLElement>('.tab-pill')
    if (!active) return 'no active tab'
    const a = active.getBoundingClientRect()
    if (!pill) return active.classList.contains('tab-on') ? 'ok' : 'nothing highlighted'
    const p = pill.getBoundingClientRect()
    // Nothing else may look selected while the pill shows.
    if (document.querySelectorAll('[role="tab"].tab-on').length) return 'two highlights'
    return Math.abs(p.left - a.left) < 1.5 && Math.abs(p.width - a.width) < 1.5
      ? 'ok'
      : `pill at ${p.left}, tab at ${a.left}`
  })
}

test('after a drag, the highlight is on the active tab and the tabs end in their slots', async ({ page }) => {
  await threeTabs(page)
  // Drag the active (last) tab to the front, then an inactive one to the end.
  const first = await tabs(page).nth(0).boundingBox()
  const last = await tabs(page).nth(2).boundingBox()
  if (!first || !last) throw new Error('tabs not visible')
  await dragTab(page, 2, first.x - (last.x + 20) + 4)
  await expect(tabs(page).nth(0)).toHaveAttribute('aria-selected', 'true')
  await expect.poll(() => highlightOnActive(page)).toBe('ok')
  await page.waitForTimeout(400)
  expect(await highlightOnActive(page)).toBe('ok')
  await dragTab(page, 1, 400)
  await page.waitForTimeout(400)
  expect(await highlightOnActive(page)).toBe('ok')
  // Settled: no tab is left offset from its slot, and none overlaps the next.
  const boxes = await tabs(page).evaluateAll((els) =>
    els.map((e) => ({
      l: e.getBoundingClientRect().left,
      r: e.getBoundingClientRect().right,
      t: getComputedStyle(e).transform,
    })),
  )
  for (const b of boxes) expect(b.t === 'none' || b.t === 'matrix(1, 0, 0, 1, 0, 0)').toBe(true)
  for (let i = 1; i < boxes.length; i++) expect(boxes[i]?.l ?? 0).toBeGreaterThanOrEqual((boxes[i - 1]?.r ?? 0) - 0.5)
})

test('after Ctrl+Shift+PageUp the highlight follows the moved tab', async ({ page }) => {
  await threeTabs(page)
  await tabs(page).nth(2).focus()
  await page.keyboard.press('Control+Shift+PageUp')
  await page.waitForTimeout(400)
  expect(await highlightOnActive(page)).toBe('ok')
})

test('dropped just over half a neighbour, a tab takes its place and stays', async ({ page }) => {
  await threeTabs(page)
  const before = await titles(page)
  const a = await tabs(page).nth(0).boundingBox()
  const b = await tabs(page).nth(1).boundingBox()
  if (!a || !b) throw new Error('tabs not visible')
  // The leading edge goes a little past the neighbour's middle.
  await dragTab(page, 0, b.x + b.width / 2 - (a.x + a.width) + 6)
  await expect.poll(() => titles(page)).toEqual([before[1], before[0], before[2]])
})

test('a dropped tab snaps into its slot: nothing glides after the release', async ({ page }) => {
  await threeTabs(page)
  const a = await tabs(page).nth(0).boundingBox()
  const c = await tabs(page).nth(2).boundingBox()
  if (!a || !c) throw new Error('tabs not visible')
  // Let go part-way, so the slot is some distance from where the tab was released.
  await dragTab(page, 0, c.x - a.x - 30)
  // Two frames after the release, every tab is already at rest in its slot.
  const moving = await page.evaluate(
    () =>
      new Promise<string[]>((done) =>
        requestAnimationFrame(() =>
          requestAnimationFrame(() =>
            done(
              [...document.querySelectorAll<HTMLElement>('[role="tablist"] [role="tab"]')]
                .filter((t) => {
                  const m = getComputedStyle(t).transform
                  return m !== 'none' && m !== 'matrix(1, 0, 0, 1, 0, 0)'
                })
                .map((t) => t.textContent ?? ''),
            ),
          ),
        ),
      ),
  )
  expect(moving).toEqual([])
  expect(await highlightOnActive(page)).toBe('ok')
})
