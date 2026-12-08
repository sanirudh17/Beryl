// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 11 (D-162): a click on a layer leads to another frame in the player; frames carry an
 * approval; "Show at every screen" mirrors a frame at each screen width; a breakpoint override
 * applies in the narrow mirror only.
 */

import { expect, type Page, test } from '@playwright/test'

type N = {
  id: string
  kind: string
  tag: string
  name?: string | null
  parent: string | null
  root?: string | null
  link?: [string, string][]
}
type W = {
  __beryl: {
    useDoc: { getState: () => { nodes: Map<string, N> } }
    useSel: { getState: () => { set: (ids: string[]) => void } }
    useUi: { getState: () => { setRightTab: (t: string) => void; setBreakpoint: (w: number | null) => void } }
  }
}

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
}

const select = (page: Page, src: string) =>
  page.evaluate((src) => {
    const w = (window as unknown as W).__beryl
    const ok = new Function('n', `return ${src}`) as (n: N) => boolean
    const n = [...w.useDoc.getState().nodes.values()].find(ok)
    w.useSel.getState().set([n?.id ?? ''])
    return n?.id ?? ''
  }, src)

test('a button leads to another frame in the player (D-162)', async ({ page }) => {
  await open(page)
  await select(page, "n.tag === 'a' || (n.tag === 'button')")
  await page.getByRole('tab', { name: 'Prototype' }).click()
  const panel = page.locator('[data-prototype-panel]')
  await panel.getByRole('button', { name: 'Go to: Nothing' }).click()
  await page.getByRole('menuitemradio', { name: 'Today — Mobile' }).click()
  await expect(panel.getByRole('button', { name: 'Transition: Dissolve' })).toBeVisible()
  await panel.getByRole('button', { name: 'Play this frame' }).click()
  const player = page.getByRole('dialog', { name: 'Prototype' })
  await expect(player).toContainText('Home — Desktop')
  const current = player.locator('iframe[title="Current frame"]')
  await expect(current).toHaveAttribute('data-frame', /.+/)
  // Click the linked layer inside the played frame.
  await current.contentFrame().locator('[data-b-go]').first().click()
  await expect(player).toContainText('Today — Mobile')
  await page.keyboard.press('Escape')
  await expect(player).toBeHidden()
})

test('a frame carries its approval on its label (D-162)', async ({ page }) => {
  await open(page)
  await select(page, "n.kind === 'frame' && n.name === 'Home — Desktop'")
  await page.getByRole('radiogroup', { name: 'Approval' }).getByRole('radio', { name: 'Approved' }).click()
  await expect(page.locator('.frame-approval-approved')).toHaveText('✓ Approved')
})

test('mirrors show a frame at each screen; a breakpoint override applies only there (D-162)', async ({ page }) => {
  await open(page)
  await select(page, "n.kind === 'frame' && n.name === 'Home — Desktop'")
  await page.getByText('Show at every screen').click()
  // One mirror per screen whose width differs from the frame's.
  await expect.poll(() => page.locator('[data-mirror-label]').count()).toBeGreaterThanOrEqual(2)
  await expect(page.locator('[data-mirror-label]').first()).toContainText('Phone 390')

  // Override the headline's size at the phone width.
  await select(page, "n.tag === 'h1'")
  await page.locator('[data-breakpoints]').getByRole('radio', { name: 'Phone 390' }).click()
  await page.getByRole('textbox', { name: 'Size' }).fill('28')
  await page.getByRole('textbox', { name: 'Size' }).press('Enter')
  const h1 = await page.evaluate(() =>
    [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()].find((n) => n.tag === 'h1'),
  )
  expect(new Map(h1?.link ?? []).get('bp-390')).toBe('font-size:28px')
  const size = (title: string) =>
    page
      .locator(`iframe[title="${title}"]`)
      .first()
      .contentFrame()
      .locator('h1')
      .evaluate((e) => getComputedStyle(e).fontSize)
  const frames = page.locator('iframe[title="Home — Desktop"]')
  await expect.poll(() => frames.count()).toBeGreaterThanOrEqual(3)
  // The desktop frame keeps its size; the phone mirror (the first mirror) takes the override.
  await expect
    .poll(() =>
      frames
        .nth(0)
        .contentFrame()
        .locator('h1')
        .evaluate((e) => getComputedStyle(e).fontSize),
    )
    .not.toBe('28px')
  await expect
    .poll(() =>
      frames
        .nth(1)
        .contentFrame()
        .locator('h1')
        .evaluate((e) => getComputedStyle(e).fontSize),
    )
    .toBe('28px')
  void size
})
