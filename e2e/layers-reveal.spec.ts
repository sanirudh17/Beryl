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
