// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 13 (D-173): the Export dialog. The menu opens it on the right kind; the frames list,
 * the half-checked "Frames" box, the formats of each kind and the summary follow the choices;
 * Escape closes it. Writing files needs the desktop app (checked live over MCP and CDP).
 */

import AxeBuilder from '@axe-core/playwright'
import { expect, test } from '@playwright/test'

test('the Export dialog follows the kind, the frames and the size', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()

  await page.getByRole('button', { name: 'Export', exact: true }).click()
  await page.getByRole('menuitem', { name: /Picture/ }).click()
  const dialog = page.locator('[data-export-dialog]')
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('radio', { name: 'PNG' })).toBeChecked()

  // Every frame starts chosen; unchecking one half-checks the "Frames" box.
  const rows = dialog.getByRole('list', { name: 'Frames to export' }).getByRole('checkbox')
  const n = await rows.count()
  expect(n).toBeGreaterThan(1)
  await rows.first().click()
  await expect(rows.first()).toHaveAttribute('aria-checked', 'false')
  await expect(dialog.getByRole('checkbox', { name: /All frames|Frames/ }).first()).toHaveAttribute(
    'aria-checked',
    'mixed',
  )

  // Vector lists SVG and PDF; Share lists one HTML file, PowerPoint, and Figma (.fig).
  await dialog.getByText('Vector', { exact: true }).click()
  await expect(dialog.getByRole('radio', { name: 'SVG' })).toBeChecked()
  await dialog.getByRole('radio', { name: 'PDF' }).click()
  await expect(dialog.getByText('One file', { exact: true })).toBeVisible()
  await dialog.getByText('Share', { exact: true }).click()
  await expect(dialog.getByRole('radio', { name: 'One HTML file' })).toBeChecked()
  await dialog.getByRole('radio', { name: 'Figma file' }).click()
  await expect(dialog.getByRole('radio', { name: 'Figma file' })).toBeChecked()

  // Outside the desktop app the button explains itself rather than failing.
  await expect(page.locator('[data-export-summary]')).toHaveText('In the desktop app')

  const axe = await new AxeBuilder({ page }).include('[data-export-dialog]').analyze()
  expect(axe.violations.map((v) => v.id)).toEqual([])

  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
})
