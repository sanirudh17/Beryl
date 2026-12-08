// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 11 (D-161): the pen tool draws a vector, booleans combine shapes into one path, and a
 * vector's anchors can be dragged.
 */

import { expect, type Page, test } from '@playwright/test'

type N = { id: string; kind: string; name?: string | null; parent: string | null; svg?: string | null }
type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        nodes: Map<string, N>
        ops: (frame: string, ops: unknown[]) => Promise<{ created: string[] } | null>
      }
    }
    useSel: { getState: () => { set: (ids: string[]) => void; ids: string[] } }
    useUi: { getState: () => { setTool: (t: string) => void } }
  }
}

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
}

const vectors = (page: Page) =>
  page.evaluate(() =>
    [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()]
      .filter((n) => n.kind === 'svg' && n.svg?.includes('<path'))
      .map((n) => n.svg as string),
  )

test('the pen draws a closed vector in the frame under it (D-161)', async ({ page }) => {
  await open(page)
  const before = (await vectors(page)).length
  const frame = page.locator('iframe').first()
  const b = (await frame.boundingBox()) as { x: number; y: number; width: number; height: number }
  await page.evaluate(() => (window as unknown as W).__beryl.useUi.getState().setTool('pen'))
  const layer = page.locator('[data-pen-layer]')
  const x = b.x + b.width * 0.7
  const y = b.y + b.height * 0.2
  await layer.click({
    position: { x: x - ((await layer.boundingBox())?.x ?? 0), y: y - ((await layer.boundingBox())?.y ?? 0) },
  })
  // A dragged point makes a curve.
  await page.mouse.move(x + 60, y)
  await page.mouse.down()
  await page.mouse.move(x + 80, y + 20, { steps: 3 })
  await page.mouse.up()
  await page.mouse.click(x + 30, y + 50)
  await page.mouse.click(x, y)
  await expect.poll(async () => (await vectors(page)).length).toBe(before + 1)
  const svg = (await vectors(page)).at(-1) as string
  expect(svg).toMatch(/d="M[^"]*C[^"]*Z"/)
  expect(svg).toContain('stroke="#1a1a1a"')
})

test('two rectangles combine into one path; its anchors drag (D-161)', async ({ page }) => {
  await open(page)
  const ids = await page.evaluate(async () => {
    const w = (window as unknown as W).__beryl
    const doc = w.useDoc.getState()
    const frame = [...doc.nodes.values()].find((n) => n.kind === 'frame' && n.name === 'Home — Desktop') as N
    const r = await doc.ops(frame.id, [
      {
        op: 'insert_html',
        parent: frame.id,
        html: '<div style="position: absolute; left: 40px; top: 40px; width: 120px; height: 80px; background-color: #2f5d3a"></div>',
        position: 'last',
      },
      {
        op: 'insert_html',
        parent: frame.id,
        html: '<div style="position: absolute; left: 100px; top: 80px; width: 120px; height: 80px; border-radius: 50%; background-color: #e0b33c"></div>',
        position: 'last',
      },
    ])
    w.useSel.getState().set(r?.created ?? [])
    return r?.created ?? []
  })
  expect(ids).toHaveLength(2)
  const before = (await vectors(page)).length
  await page.getByRole('button', { name: 'Subtract' }).click()
  await expect.poll(async () => (await vectors(page)).length).toBe(before + 1)
  const svg = (await vectors(page)).at(-1) as string
  expect(svg).toContain('fill="#2f5d3a"')
  expect(svg).toContain('fill-rule="evenodd"')
  const gone = await page.evaluate(
    (ids) => ids.every((id) => !(window as unknown as W).__beryl.useDoc.getState().nodes.has(id)),
    ids,
  )
  expect(gone).toBe(true)

  // Edit points: drag the first anchor; the path changes.
  await page.getByRole('button', { name: 'Edit points' }).click()
  const anchor = page.locator('[data-path-editor]').getByRole('slider', { name: 'Anchor 1', exact: true })
  await expect(anchor).toBeVisible()
  const a = (await anchor.boundingBox()) as { x: number; y: number }
  await page.mouse.move(a.x + 4, a.y + 4)
  await page.mouse.down()
  await page.mouse.move(a.x - 26, a.y - 26, { steps: 4 })
  await page.mouse.up()
  await expect.poll(async () => (await vectors(page)).at(-1)).not.toBe(svg)
  await page.keyboard.press('Escape')
  await expect(page.locator('[data-path-editor]')).toBeHidden()
})
