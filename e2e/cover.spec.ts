// SPDX-License-Identifier: AGPL-3.0-only
/** D-284: a frame behind a solid one paints nothing, and comes back when anything of it can show. */

import { expect, test } from '@playwright/test'

type N = {
  id: string
  name?: string | null
  kind: string
  parent: string | null
  frame?: { x: number; y: number; w: number; h: number }
}
type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        nodes: Map<string, N>
        ops: (f: string, o: object[]) => Promise<unknown>
        updateFrame: (id: string, box: object) => Promise<unknown>
      }
    }
    useSel: { getState: () => { set: (ids: string[]) => void } }
  }
}

test('a frame behind a solid one paints nothing until it can be seen', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.evaluate(() => {
    const b = (window as unknown as W).__beryl
    const f = [...b.useDoc.getState().nodes.values()].find((n) => n.name === 'Home — Desktop')
    if (f) b.useSel.getState().set([f.id])
  })
  await page.keyboard.press('Control+d')
  const below = page.locator('iframe.frame-view[title="Home — Desktop"]')
  const copy = page.locator('iframe.frame-view[title="Home — Desktop copy"]')
  await expect(copy).toHaveCSS('visibility', 'visible')
  await expect(below).toHaveCSS('visibility', 'visible')

  const change = (dx: number, styles?: Record<string, string>) =>
    page.evaluate(
      async ([dx, styles]) => {
        const d = (window as unknown as W).__beryl.useDoc.getState()
        const all = [...d.nodes.values()]
        const at = all.find((n) => n.name === 'Home — Desktop')?.frame
        const c = all.find((n) => n.name === 'Home — Desktop copy')
        if (!at || !c) throw new Error('no frames')
        await d.updateFrame(c.id, { ...at, x: at.x + dx })
        if (styles) await d.ops(c.id, [{ op: 'set_styles', id: c.id, styles }])
      },
      [dx, styles] as const,
    )
  await change(0, { background: '#ffffff' })
  await expect(below).toHaveCSS('visibility', 'hidden')
  await expect(copy).toHaveCSS('visibility', 'visible')
  // An edge peeks out.
  await change(40)
  await expect(below).toHaveCSS('visibility', 'visible')
  await change(0)
  await expect(below).toHaveCSS('visibility', 'hidden')
  // The one on top can be seen through, then has round corners.
  await change(0, { background: 'rgb(255 255 255 / 0.5)' })
  await expect(below).toHaveCSS('visibility', 'visible')
  await change(0, { background: '#ffffff', 'border-radius': '24px' })
  await expect(below).toHaveCSS('visibility', 'visible')
  await change(0, { 'border-radius': '0px' })
  await expect(below).toHaveCSS('visibility', 'hidden')
  // Without the one on top, it is back.
  await page.evaluate(() => {
    const b = (window as unknown as W).__beryl
    const c = [...b.useDoc.getState().nodes.values()].find((n) => n.name === 'Home — Desktop copy')
    if (c) b.useSel.getState().set([c.id])
  })
  await page.keyboard.press('Delete')
  await expect(copy).toHaveCount(0)
  await expect(below).toHaveCSS('visibility', 'visible')
})
