// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 13 (D-176–D-178): Import report, missing-font swap dialog, and narrow-interface Segmented
 * layout safety.
 */

import AxeBuilder from '@axe-core/playwright'
import { expect, test } from '@playwright/test'

const SAMPLE_REPORT = {
  id: 'rep-demo-1',
  project: 'demo',
  page: 'page-1',
  source: 'MarketingHero.fig',
  format: 'fig',
  schemaVersion: 'fig-kiwi v102',
  elapsedMs: 42,
  frameIds: ['home-desktop'],
  tokensImported: 6,
  componentsImported: 2,
  exact: 18,
  approximated: 2,
  rasterized: 0,
  failed: 0,
  nodes: [
    {
      nodeId: 'home-desktop',
      sourceId: '1:10',
      name: 'Hero Section',
      kind: 'frame',
      status: 'exact',
      reason: '',
    },
    {
      nodeId: 'home-desktop',
      sourceId: '1:11',
      name: 'Headline',
      kind: 'text',
      status: 'exact',
      reason: '',
    },
    {
      nodeId: 'home-desktop',
      sourceId: '1:12',
      name: 'Background Glow',
      kind: 'frame',
      status: 'approximated',
      reason: 'diamond gradient approximated as radial gradient',
    },
    {
      nodeId: 'home-desktop',
      sourceId: '1:13',
      name: 'Corner Mask',
      kind: 'frame',
      status: 'approximated',
      reason: 'mask layer approximated via overflow clip',
    },
  ],
  missingFonts: [
    {
      family: 'SF Pro Display',
      suggestedSwap: 'Inter',
      nodeIds: ['home-desktop'],
      count: 4,
    },
    {
      family: 'Circular Std',
      suggestedSwap: 'DM Sans',
      nodeIds: ['home-desktop'],
      count: 2,
    },
  ],
  warnings: [],
}

test('Import report filters nodes, swaps missing fonts, and passes axe', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()

  // Open the Import report dialog with a realistic Figma report via the preview bridge.
  await page.evaluate((rep) => {
    const b = (
      window as unknown as { __beryl: { useImportReport: { getState: () => { show: (r: unknown) => void } } } }
    ).__beryl
    b.useImportReport.getState().show(rep)
  }, SAMPLE_REPORT)

  const report = page.locator('[data-import-report]')
  await expect(report).toBeVisible()
  await expect(report.getByText('MarketingHero.fig')).toBeVisible()
  // Starts on "Needs attention" when approximated/rasterized/failed > 0.
  await expect(report.getByText('Background Glow')).toBeVisible()
  await expect(report.getByText('Headline')).toHaveCount(0)

  // Switch filter to All to see exact nodes too.
  await report.getByRole('radio', { name: /All \(20\)/ }).click()
  await expect(report.getByText('Headline')).toBeVisible()

  const axeReport = await new AxeBuilder({ page }).include('[data-import-report]').analyze()
  expect(axeReport.violations.map((v) => v.id)).toEqual([])

  // Open the missing-font swap dialog.
  await report.getByRole('button', { name: 'Swap fonts…' }).click()
  const fontsDialog = page.locator('[data-missing-fonts]')
  await expect(fontsDialog).toBeVisible()
  await expect(fontsDialog.getByText('SF Pro Display')).toBeVisible()
  await expect(fontsDialog.getByLabel('Replace SF Pro Display with')).toHaveValue('Inter')
  await expect(fontsDialog.getByLabel('Replace Circular Std with')).toHaveValue('DM Sans')

  const axeFonts = await new AxeBuilder({ page }).include('[data-missing-fonts]').analyze()
  expect(axeFonts.violations.map((v) => v.id)).toEqual([])

  // Change one swap and apply.
  await fontsDialog.getByLabel('Replace SF Pro Display with').selectOption('Geist')
  await fontsDialog.getByRole('button', { name: 'Apply swaps' }).click()
  await expect(fontsDialog).toHaveCount(0)
  await expect(report.getByText('Swap fonts…')).toHaveCount(0)

  await page.keyboard.press('Escape')
  await expect(report).toHaveCount(0)
})

test('Segmented controls in narrow inspector never overlap sibling radio labels', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click()

  // Check every radiogroup inside the inspector has non-overlapping radio bounding boxes.
  const overlaps = await page.evaluate(() => {
    const inspector = document.querySelector('[aria-label="Inspector"]') ?? document.body
    const groups = inspector.querySelectorAll('[role="radiogroup"]')
    const bad: string[] = []
    for (const g of groups) {
      const radios = [...g.querySelectorAll<HTMLElement>('[role="radio"]')]
      const rects = radios.map((r) => ({ text: r.textContent?.trim() ?? '', r: r.getBoundingClientRect() }))
      for (let i = 0; i < rects.length; i++) {
        for (let j = i + 1; j < rects.length; j++) {
          const ri = rects[i]
          const rj = rects[j]
          if (!ri || !rj) continue
          const a = ri.r
          const b = rj.r
          if (a.width === 0 || b.width === 0) continue
          const ox = Math.min(a.right, b.right) - Math.max(a.left, b.left)
          const oy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top)
          if (ox > 1 && oy > 1) {
            bad.push(`${g.getAttribute('aria-label')}: "${ri.text}" overlaps "${rj.text}"`)
          }
        }
      }
    }
    return bad
  })
  expect(overlaps).toEqual([])
})

test('layers that ignore Auto Layout have their own list', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  const nodes = SAMPLE_REPORT.nodes.map((n, i) => ({ ...n, fixed: i === 2 }))
  await page.evaluate(
    (r) => {
      ;(
        window as unknown as { __beryl: { useImportReport: { setState: (s: object) => void } } }
      ).__beryl.useImportReport.setState({ report: r, open: true })
    },
    { ...SAMPLE_REPORT, missingFonts: [], nodes },
  )
  const dialog = page.locator('[data-import-report]')
  await dialog.getByRole('radio', { name: 'Fixed position (1)' }).click()
  await expect(dialog.getByRole('listitem')).toHaveCount(1)
  await expect(dialog.getByRole('listitem')).toContainText('Background Glow')
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/figma-fixed.png` })
})
