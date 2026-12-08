// SPDX-License-Identifier: AGPL-3.0-only
/** Still frames (D-160): an unselected frame holds its motion a second after it settles; selecting it plays. */

import { expect, test } from '@playwright/test'

test('an unselected frame holds its animations; selecting it plays them (D-160)', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.keyboard.press('Escape')
  const frame = page.locator('iframe[title="Home — Desktop"]').first().contentFrame()
  await frame.locator('h1').first().waitFor()
  const state = () =>
    frame.locator('body').evaluate(() =>
      document
        .getAnimations()
        .map((a) => a.playState)
        .join(','),
    )

  // A running animation, then a change: a second after it settles, the frame holds it.
  await frame
    .locator('body')
    .evaluate(() =>
      document
        .querySelector('h1')
        ?.animate([{ opacity: 1 }, { opacity: 0.5 }], { duration: 800, iterations: Infinity }),
    )
  await page.evaluate(async () => {
    const d = (
      window as unknown as {
        __beryl: {
          useDoc: {
            getState: () => {
              nodes: Map<string, { id: string; kind: string; tag: string; name?: string | null }>
              ops: (f: string, o: unknown[]) => Promise<unknown>
            }
          }
        }
      }
    ).__beryl.useDoc.getState()
    const f = [...d.nodes.values()].find((x) => x.kind === 'frame' && x.name === 'Home — Desktop')?.id ?? ''
    const h1 = [...d.nodes.values()].find((x) => x.tag === 'h1')?.id ?? ''
    await d.ops(f, [{ op: 'set_styles', id: h1, styles: { 'letter-spacing': '-0.01em' } }])
  })
  await expect.poll(state, { timeout: 4000 }).toBe('paused')

  // Selecting the frame plays it.
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click()
  await expect.poll(state, { timeout: 4000 }).toBe('running')
})
