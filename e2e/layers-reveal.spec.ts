// SPDX-License-Identifier: AGPL-3.0-only
/** Picking a layer in Layers brings it into view at once when it is out of view, and moves nothing when it is in view. */

import { expect, type Page, test } from '@playwright/test'

type View = { zoom: number; panX: number; panY: number }
const view = (page: Page) =>
  page.evaluate(() => {
    const { zoom, panX, panY } = (
      window as never as { __beryl: { useUi: { getState: () => View } } }
    ).__beryl.useUi.getState()
    return { zoom, panX, panY }
  })
const setView = (page: Page, v: View) =>
  page.evaluate(
    (v) =>
      (window as never as { __beryl: { useUi: { getState: () => { setView: (v: View) => void } } } }).__beryl.useUi
        .getState()
        .setView(v),
    v,
  )

test('a layer out of view is brought into view; one in view does not move the canvas', async ({ page }) => {
  await page.goto('/')
  const frame = page.getByRole('treeitem', { name: /Home — Desktop/ })
  await expect(frame).toBeVisible()
  const canvas = page.locator('[data-canvas], main').first()
  const box = (await canvas.boundingBox()) ?? { x: 0, y: 0, width: 1280, height: 720 }

  // Far away from every frame: picking the frame jumps to it, at once, at the same zoom.
  await setView(page, { zoom: 0.5, panX: -40000, panY: -40000 })
  await frame.click({ position: { x: 120, y: 10 } })
  const after = await view(page)
  expect(after.panX).not.toBe(-40000)
  expect(after.zoom).toBeLessThanOrEqual(0.5)
  const r = await page.evaluate(() => {
    const b = (
      window as never as {
        __beryl: {
          useDoc: {
            getState: () => {
              nodes: Map<string, { name?: string; frame?: { x: number; y: number; w: number; h: number } }>
            }
          }
        }
      }
    ).__beryl.useDoc.getState()
    const f = [...b.nodes.values()].find((n) => n.name?.startsWith('Home — Desktop'))
    return f?.frame ?? null
  })
  expect(r).not.toBeNull()
  if (r) {
    const cx = (r.x + r.w / 2) * after.zoom + after.panX
    const cy = (r.y + r.h / 2) * after.zoom + after.panY
    expect(cx).toBeGreaterThan(0)
    expect(cx).toBeLessThan(box.x + box.width)
    expect(cy).toBeGreaterThan(0)
    expect(cy).toBeLessThan(box.y + box.height)
  }

  // Already in view: a second pick leaves the canvas where it is.
  await frame.click({ position: { x: 120, y: 10 } })
  expect(await view(page)).toEqual(after)
})

test('a layer inside a frame that is out of view is brought into view', async ({ page }) => {
  await page.goto('/')
  const frame = page.getByRole('treeitem', { name: /Home — Desktop/ })
  await expect(frame).toBeVisible()
  const arrow = frame.getByRole('button', { name: /^(Expand|Collapse)$/ })
  if ((await arrow.getAttribute('aria-label')) === 'Expand') await arrow.click()
  const child = page.getByRole('treeitem').nth(1)
  await expect(child).toBeVisible()
  // A layer inside the frame, not another frame.
  expect(Number(await child.getAttribute('aria-level'))).toBeGreaterThan(Number(await frame.getAttribute('aria-level')))
  await setView(page, { zoom: 1, panX: -60000, panY: -60000 })
  await page.waitForTimeout(300)
  await child.click({ position: { x: 140, y: 10 } })
  const after = await view(page)
  expect(after.panX).not.toBe(-60000)
})

type Box = { x: number; y: number; w: number; h: number }
type Beryl = {
  useDoc: {
    getState: () => {
      nodes: Map<string, { id: string; name?: string; parent?: string | null; frame?: Box; text?: { text: string }[] }>
      ops: (frame: string, ops: object[]) => Promise<unknown>
    }
  }
  useMeasure: { getState: () => { frames: Map<string, Map<string, Box>> } }
  useUi: { getState: () => View }
}

/** A layer's box on screen, from its frame's place and the frame's last measure; null if unmeasured. */
const screenBox = (page: Page, text: string) =>
  page.evaluate((text) => {
    const b = (window as never as { __beryl: Beryl }).__beryl
    const { nodes } = b.useDoc.getState()
    const n = [...nodes.values()].find((x) => x.text?.[0]?.text === text)
    const f = [...nodes.values()].find((x) => x.name?.startsWith('Home — Desktop'))
    if (!n || !f?.frame) return null
    const r = b.useMeasure.getState().frames.get(f.id)?.get(n.id)
    if (!r) return null
    const { zoom, panX, panY } = b.useUi.getState()
    return { x: (f.frame.x + r.x) * zoom + panX, y: (f.frame.y + r.y) * zoom + panY, w: r.w * zoom, h: r.h * zoom }
  }, text)

test('a layer added while its frame was off screen is brought into view, at the same zoom', async ({ page }) => {
  await page.goto('/')
  const frame = page.getByRole('treeitem', { name: /Home — Desktop/ })
  await expect(frame).toBeVisible()
  // Look far away, then add a layer to the frame: an off-screen frame cannot measure it yet.
  await setView(page, { zoom: 1, panX: -60000, panY: -60000 })
  await page.waitForTimeout(300)
  await page.evaluate(async () => {
    const d = (window as never as { __beryl: Beryl }).__beryl.useDoc.getState()
    const f = [...d.nodes.values()].find((x) => x.name?.startsWith('Home — Desktop'))
    if (f)
      await d.ops(f.id, [
        { op: 'insert_html', parent: f.id, html: '<p style="width: 200px">Off screen probe</p>', position: 'last' },
      ])
  })
  await page.waitForTimeout(500)
  expect(await screenBox(page, 'Off screen probe')).toBeNull()

  const arrow = frame.getByRole('button', { name: /^(Expand|Collapse)$/ })
  if ((await arrow.getAttribute('aria-label')) === 'Expand') await arrow.click()
  const row = page.getByRole('treeitem', { name: /Off screen probe/ })
  await row.scrollIntoViewIfNeeded()
  await row.click({ position: { x: 140, y: 10 } })

  // Once the frame is on screen it measures the layer, and the view settles on the layer itself.
  const canvas = (await page.locator('[data-canvas], main').first().boundingBox()) ?? {
    x: 0,
    y: 0,
    width: 1280,
    height: 720,
  }
  await expect
    .poll(async () => {
      const b = await screenBox(page, 'Off screen probe')
      if (!b) return 'unmeasured'
      const inside =
        b.x >= canvas.x &&
        b.y >= canvas.y &&
        b.x + b.w <= canvas.x + canvas.width &&
        b.y + b.h <= canvas.y + canvas.height
      return inside ? 'in view' : 'out of view'
    })
    .toBe('in view')
  expect((await view(page)).zoom).toBe(1)
})

test('a layer in another frame moves the view even when it is in view; one in the same frame does not', async ({
  page,
}) => {
  await page.goto('/')
  const home = page.getByRole('treeitem', { name: /Home — Desktop/ })
  const mobile = page.getByRole('treeitem', { name: /Today — Mobile/ })
  await expect(mobile).toBeVisible()
  // Both frames small and in the middle of the screen.
  await setView(page, { zoom: 0.2, panX: 420, panY: 220 })
  await home.click({ position: { x: 120, y: 10 } })
  const before = await view(page)
  expect(before).toEqual({ zoom: 0.2, panX: 420, panY: 220 })

  await mobile.click({ position: { x: 120, y: 10 } })
  const after = await view(page)
  expect(after).not.toEqual(before)

  // Same frame again, and a layer inside it: nothing moves.
  await mobile.click({ position: { x: 120, y: 10 } })
  expect(await view(page)).toEqual(after)
  // Only Mobile open, so the first row one level down is inside it.
  const homeArrow = home.getByRole('button', { name: /^(Expand|Collapse)$/ })
  if ((await homeArrow.getAttribute('aria-label')) === 'Collapse') await homeArrow.click()
  const arrow = mobile.getByRole('button', { name: /^(Expand|Collapse)$/ })
  if ((await arrow.getAttribute('aria-label')) === 'Expand') await arrow.click()
  const inside = page.getByRole('treeitem', { level: Number(await mobile.getAttribute('aria-level')) + 1 }).first()
  await inside.click({ position: { x: 140, y: 10 } })
  expect(await view(page)).toEqual(after)
})
