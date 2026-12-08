// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 10: tastes (D-159). In the browser preview a picture is drafted into a taste (the desktop
 * app measures and builds boards, covered by the Rust tests and the live check); the taste becomes
 * the project's, reaches the agents' context, and applies to a frame. Screens go to
 * docs/screens/10-design-system/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '10-design-system'

type W = {
  __beryl: {
    designLines: (p: string | null) => string[]
    useDoc: {
      getState: () => {
        project: { id: string } | null
        nodes: Map<string, { id: string; name?: string | null; kind: string; link?: [string, string][] }>
      }
    }
    useSel: { getState: () => { set: (ids: string[]) => void } }
  }
}

async function open(page: Page, query = '') {
  await page.goto(`/?${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
}

/** A 120×80 poster: navy ground, cream band, a blue accent stripe, as PNG bytes. */
async function poster(page: Page): Promise<Buffer> {
  const url = await page.evaluate(() => {
    const c = document.createElement('canvas')
    c.width = 120
    c.height = 80
    const x = c.getContext('2d') as CanvasRenderingContext2D
    x.fillStyle = '#10141c'
    x.fillRect(0, 0, 120, 52)
    x.fillStyle = '#e8e4da'
    x.fillRect(0, 52, 120, 20)
    x.fillStyle = '#3d8bff'
    x.fillRect(0, 72, 120, 8)
    return c.toDataURL('image/png')
  })
  return Buffer.from(url.split(',')[1] ?? '', 'base64')
}

async function extract(page: Page) {
  const panel = page.locator('[data-system-panel]')
  await panel.getByRole('button', { name: 'Extract a taste' }).click()
  await expect(page.getByRole('menu', { name: 'Extract a taste from' })).toBeVisible()
  const chooser = page.waitForEvent('filechooser')
  await page.getByRole('menuitem', { name: 'A picture…' }).click()
  await (await chooser).setFiles({ name: 'night-poster.png', mimeType: 'image/png', buffer: await poster(page) })
  await expect(panel.locator('[data-taste="night poster"]')).toBeVisible()
  return panel
}

test('a picture becomes a taste that agents design in, and a frame takes it (D-159)', async ({ page }) => {
  await open(page)
  const panel = await extract(page)
  const row = panel.locator('[data-taste="night poster"]')
  await expect(row.locator('[data-taste-rules] li')).toHaveCount(3)
  await expect(row).toContainText('Picture · night-poster.png')

  // Make it the project's taste: the agents' context carries it.
  await row.getByRole('button', { name: 'Use night poster as the project’s taste' }).click()
  await expect(row.getByRole('button', { name: 'Use night poster as the project’s taste' })).toHaveAttribute(
    'aria-pressed',
    'true',
  )
  const lines = await page.evaluate(() => {
    const w = (window as unknown as W).__beryl
    return w.designLines(w.useDoc.getState().project?.id ?? null)
  })
  expect(lines.some((l) => l.startsWith('Taste "night poster"'))).toBe(true)
  expect(lines.some((l) => l.includes('ground #'))).toBe(true)

  // A frame takes it from its inspector.
  await page.evaluate(() => {
    const w = (window as unknown as W).__beryl
    const f =
      [...w.useDoc.getState().nodes.values()].find((n) => n.kind === 'frame' && n.name === 'Home — Desktop')?.id ?? ''
    w.useSel.getState().set([f])
  })
  await page.getByRole('button', { name: /^Frame taste/ }).click()
  await page.getByRole('menuitemradio', { name: 'night poster', exact: true }).click()
  await expect
    .poll(() =>
      page.evaluate(() => {
        const w = (window as unknown as W).__beryl
        const f = [...w.useDoc.getState().nodes.values()].find((n) => n.kind === 'frame' && n.name === 'Home — Desktop')
        return f?.link?.find(([k]) => k === 'taste')?.[1] ?? null
      }),
    )
    .toMatch(/^t/)
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`taste screens: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS, 'screens only')
    await open(page, `theme=${theme}&material=${material}`)
    const panel = await extract(page)
    await panel
      .locator('[data-taste="night poster"]')
      .getByRole('button', { name: 'Use night poster as the project’s taste' })
      .click()
    await panel.locator('[data-taste="night poster"]').scrollIntoViewIfNeeded()
    await page.waitForTimeout(250)
    await page.screenshot({ path: `docs/screens/${STEP}/taste-panel-${theme}-${material}.png` })
  })
}
