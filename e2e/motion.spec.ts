// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 11 (D-160): a picture dropped on the canvas offers to extract its taste; a layer takes a
 * motion from the inspector, written as one `animation` declaration.
 */

import { expect, type Page, test } from '@playwright/test'

type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        nodes: Map<
          string,
          { id: string; kind: string; frame?: unknown; parent: string | null; style: [string, string][] }
        >
      }
    }
    useSel: { getState: () => { set: (ids: string[]) => void } }
  }
}

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
}

test('a picture dropped on the canvas becomes a taste (D-160)', async ({ page }) => {
  await open(page)
  await page.evaluate(async () => {
    const c = document.createElement('canvas')
    c.width = 90
    c.height = 60
    const x = c.getContext('2d') as CanvasRenderingContext2D
    x.fillStyle = '#f3f7ee'
    x.fillRect(0, 0, 90, 40)
    x.fillStyle = '#2f5d3a'
    x.fillRect(0, 40, 90, 14)
    x.fillStyle = '#e0b33c'
    x.fillRect(0, 54, 90, 6)
    const blob = await new Promise<Blob>((r) => c.toBlob((b) => r(b as Blob), 'image/png'))
    const dt = new DataTransfer()
    dt.items.add(new File([blob], 'meadow.png', { type: 'image/png' }))
    const canvas = document.querySelector('[aria-label="Canvas"]') as HTMLElement
    const r = canvas.getBoundingClientRect()
    const at = { clientX: r.left + 200, clientY: r.top + 160, bubbles: true, cancelable: true, dataTransfer: dt }
    canvas.dispatchEvent(new DragEvent('dragover', at))
    canvas.dispatchEvent(new DragEvent('drop', at))
  })
  const card = page.getByRole('dialog', { name: 'Extract a taste' })
  await expect(card).toContainText('meadow.png')
  await card.getByRole('button', { name: 'Extract a taste' }).click()
  await expect(card.getByRole('status')).toContainText('“meadow” is ready')
  await card.getByRole('button', { name: 'Close' }).click()
  await expect(card).toBeHidden()
  await expect(page.locator('[data-system-panel] [data-taste="meadow"]')).toBeVisible()
})

test('a layer takes a motion from the inspector (D-160)', async ({ page }) => {
  await open(page)
  const id = await page.evaluate(() => {
    const w = (window as unknown as W).__beryl
    const n = [...w.useDoc.getState().nodes.values()].find((n) => n.kind === 'el' && n.parent)
    w.useSel.getState().set([n?.id ?? ''])
    return n?.id ?? ''
  })
  const style = () =>
    page.evaluate(
      (id) =>
        new Map((window as unknown as W).__beryl.useDoc.getState().nodes.get(id)?.style ?? []).get('animation') ?? null,
      id,
    )
  await page.getByRole('button', { name: 'Motion: None' }).click()
  await page.getByRole('menuitemradio', { name: 'rise' }).click()
  await expect.poll(style).toBe('rise 420ms ease-out both')
  await page.getByRole('radio', { name: 'Loop' }).click()
  await expect.poll(style).toBe('rise 420ms ease-out infinite both')
  await page.getByRole('button', { name: 'Motion: rise' }).click()
  await page.getByRole('menuitemradio', { name: 'None' }).click()
  await expect.poll(style).toBeNull()
})
