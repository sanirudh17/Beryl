// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Many tokens, calmly (D-208): each group folds, its colours as a palette of swatches read out by
 * name and value, names without the prefix the group shares. Screens with SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '22-tokens'

async function seed(page: Page, query = '') {
  await page.goto(`/${query ? `?${query}` : ''}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  // Beryl's own stores, through the preview's test handle: importing `/src/...` here would load a
  // second copy of a module the app holds under a `?t=` URL after an edit, with no project open.
  await page.evaluate(async () => {
    type Api = {
      useDoc: { getState: () => { project: { id: string } | null } }
      useDesign: { getState: () => { load: (p: string) => Promise<unknown> } }
      designApi: { putToken: (p: string, t: object) => Promise<unknown> }
    }
    const { useDoc, useDesign, designApi } = (window as unknown as { __beryl: Api }).__beryl
    // The preview project opens just after the home tree shows; under load, wait for it.
    for (let i = 0; i < 200 && !useDoc.getState().project; i++) await new Promise((r) => setTimeout(r, 25))
    const p = useDoc.getState().project?.id
    if (!p) throw new Error('the preview project did not open')
    const roles = ['accent', 'accent-ink', 'ground', 'ink', 'ink-soft', 'line']
    const sets: [string, string, string[]][] = [
      ['taste-brand', 'brand', ['#3d8bff', '#111111', '#10141c', '#e8e4da', '#969592', '#2a2d33']],
      ['taste-paper', 'paper', ['#b4532a', '#ffffff', '#fbf7f0', '#2b2118', '#6b5d50', '#eae9e8']],
    ]
    for (const [group, pre, cols] of sets) {
      for (const [i, c] of cols.entries())
        await designApi.putToken(p, { name: `${pre}-${roles[i]}`, kind: 'color', light: c, group })
      await designApi.putToken(p, { name: `${pre}-radius`, kind: 'dimension', light: '8px', group })
      await designApi.putToken(p, { name: `${pre}-sans`, kind: 'font', light: '"Inter", system-ui', group })
    }
    await useDesign.getState().load(p)
  })
  await page.keyboard.press('Escape')
  return page.locator('[data-system-panel]')
}

test('groups fold, colours read out by name, names drop the shared prefix', async ({ page }) => {
  const panel = await seed(page)
  const first = panel.getByRole('button', { name: /^Brand/ })
  const second = panel.getByRole('button', { name: /^Paper/ })
  // Only the first group starts open.
  await expect(first).toHaveAttribute('aria-expanded', 'true')
  await expect(second).toHaveAttribute('aria-expanded', 'false')
  await expect(panel.locator('[data-token="paper-accent"]')).toHaveCount(0)
  // A swatch reads out its short name and value.
  await panel.locator('[data-token="brand-accent"]').hover()
  await expect(panel.getByText('#3d8bff')).toBeVisible()
  await expect(panel.getByText('accent', { exact: true })).toBeVisible()
  // Other kinds are rows: the font by its family alone.
  await expect(panel.locator('[data-token="brand-sans"]')).toContainText('Inter')
  await expect(panel.locator('[data-token="brand-sans"]')).not.toContainText('system-ui')
  // Opening the second group shows its swatches.
  await second.click()
  await expect(panel.locator('[data-token="paper-accent"]')).toBeVisible()
  // Clicking a swatch still opens its editor.
  await panel.locator('[data-token="paper-accent"]').click()
  await expect(page.locator('[data-token-editor]')).toBeVisible()
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`screen: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS)
    const panel = await seed(page, `theme=${theme}&material=${material}`)
    await panel.locator('[data-token="brand-accent"]').hover()
    await page.waitForTimeout(300)
    const b = await panel.boundingBox()
    if (!b) throw new Error('no panel')
    await page.screenshot({
      path: `docs/screens/${STEP}/tokens-${theme}-${material}.png`,
      clip: { x: b.x - 8, y: b.y - 8, width: b.width + 16, height: Math.min(460, b.height + 16) },
    })
  })
}
