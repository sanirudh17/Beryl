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

/** Per frame for ~320 ms: the newest slot's width and the tab's own width inside it. */
async function sampleSlot(page: Page, selector: string) {
  return page.evaluate(
    (sel) =>
      new Promise<{ slot: number; tab: number }[]>((done) => {
        const out: { slot: number; tab: number }[] = []
        const start = performance.now()
        // Timed from when the slot shows: on a busy computer the click can take a while to land.
        let t0 = 0
        const step = () => {
          const slot = document.querySelector<HTMLElement>(sel)
          const tab = slot?.querySelector<HTMLElement>('[role="tab"]')
          if (slot && tab)
            out.push({ slot: slot.getBoundingClientRect().width, tab: tab.getBoundingClientRect().width })
          if (slot && !t0) t0 = performance.now()
          const now = performance.now()
          if (t0 ? now - t0 < 320 : now - start < 5000) requestAnimationFrame(step)
          else done(out)
        }
        step()
      }),
    selector,
  )
}

test('a new tab grows in its slot without its label reflowing', async ({ page }) => {
  await threeTabs(page)
  const [frames] = await Promise.all([
    sampleSlot(page, '.tab-opening'),
    page.getByRole('button', { name: 'New file' }).click(),
  ])
  expect(frames.length).toBeGreaterThan(3)
  const tabW = frames[0]?.tab ?? 0
  // The slot grows from (near) nothing to the tab's width, never past it.
  expect(frames[0]?.slot ?? 99).toBeLessThan(tabW * 0.6)
  for (let i = 1; i < frames.length; i++)
    expect(frames[i]?.slot ?? 0).toBeGreaterThanOrEqual((frames[i - 1]?.slot ?? 0) - 0.5)
  // The tab inside keeps one width the whole time: clipped, not squeezed.
  for (const f of frames) expect(Math.abs(f.tab - tabW)).toBeLessThan(0.5)
  await expect(page.locator('.tab-slot')).toHaveCount(0)
  await expect(tabs(page)).toHaveCount(4)
  await expect.poll(() => highlightOnActive(page)).toBe('ok')
})

test('a closed tab shrinks away in place and its neighbour is active at once', async ({ page }) => {
  await threeTabs(page)
  const before = await titles(page)
  const width = (await tabs(page).nth(2).boundingBox())?.width ?? 0
  await tabs(page).nth(2).hover()
  const [frames] = await Promise.all([sampleSlot(page, '.tab-closing'), tabs(page).nth(2).getByTitle('Close').click()])
  // The neighbour takes over immediately; the closed tab is no longer a tab to anyone.
  await expect(tabs(page)).toHaveCount(2)
  await expect(tabs(page).nth(1)).toHaveAttribute('aria-selected', 'true')
  expect(await titles(page)).toEqual([before[0], before[1]])
  expect(frames.length).toBeGreaterThan(3)
  expect(frames[0]?.slot ?? 0).toBeGreaterThan(width * 0.5)
  for (let i = 1; i < frames.length; i++)
    expect(frames[i]?.slot ?? 99).toBeLessThanOrEqual((frames[i - 1]?.slot ?? 99) + 0.5)
  for (const f of frames) expect(Math.abs(f.tab - width)).toBeLessThan(1)
  await expect(page.locator('[data-ghost]')).toHaveCount(0)
  await expect.poll(() => highlightOnActive(page)).toBe('ok')
})

test('more tabs than fit scroll, and never cover the search or the window buttons', async ({ page }) => {
  await page.goto('/')
  await expect(tabs(page)).toHaveCount(1)
  const add = page.getByRole('button', { name: 'New file' })
  for (let i = 0; i < 24; i++) await add.click()
  await expect(tabs(page)).toHaveCount(25)
  await page.waitForTimeout(500)
  const row = page.getByRole('tablist', { name: 'Open files' })
  const right = async (l: ReturnType<Page['locator']>) => {
    const b = await l.boundingBox()
    return b ? b.x + b.width : 0
  }
  const search = await page.getByRole('button', { name: 'Search and run commands' }).boundingBox()
  expect(await right(add)).toBeLessThanOrEqual(search?.x ?? 0)
  // The newest tab is the active one, and it is in view.
  await expect(tabs(page).last()).toHaveAttribute('aria-selected', 'true')
  expect(await right(tabs(page).last())).toBeLessThanOrEqual((await right(row)) + 1)
  await expect(tabs(page).last()).toHaveClass(/tab-on/)
  // The wheel reaches the first one.
  await row.hover()
  await page.mouse.wheel(0, -5000)
  await expect.poll(() => row.evaluate((e) => e.scrollLeft)).toBe(0)
  await tabs(page).first().click()
  await expect(tabs(page).first()).toHaveAttribute('aria-selected', 'true')
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/tabs-full.png` })
})
