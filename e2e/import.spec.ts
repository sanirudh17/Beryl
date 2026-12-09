// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 13 (D-174): import. A pasted picture becomes an image layer in the selected frame; a
 * dropped picture is offered as a layer (or a taste) and lands where it was dropped; a pasted SVG
 * stays editable markup without its scripts; the web page dialog says what it will do and only
 * accepts an address. Assets and the page reader need the desktop app (checked live over MCP).
 */

import AxeBuilder from '@axe-core/playwright'
import { expect, type Page, test } from '@playwright/test'

type N = {
  id: string
  kind: string
  tag: string
  name?: string | null
  parent: string | null
  root?: string | null
  svg?: string | null
}
type W = {
  __beryl: {
    useDoc: { getState: () => { nodes: Map<string, N> } }
    useSel: { getState: () => { set: (ids: string[]) => void } }
  }
}

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
  // Select the frame, so a paste goes into it.
  return page.evaluate(() => {
    const w = (window as unknown as W).__beryl
    const f = [...w.useDoc.getState().nodes.values()].find((n) => n.kind === 'frame' && n.name === 'Home — Desktop')
    w.useSel.getState().set([f?.id ?? ''])
    return f?.id ?? ''
  })
}

const layers = (page: Page) =>
  page.evaluate(() =>
    [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()].map((n) => ({
      tag: n.tag,
      name: n.name ?? '',
      root: n.root ?? null,
      kind: n.kind,
    })),
  )

test('a pasted picture and a pasted SVG become layers in the selected frame', async ({ page }) => {
  const frame = await open(page)
  await page.evaluate(async () => {
    const c = document.createElement('canvas')
    c.width = 120
    c.height = 80
    const x = c.getContext('2d') as CanvasRenderingContext2D
    x.fillStyle = '#2f5d3a'
    x.fillRect(0, 0, 120, 80)
    const blob = await new Promise<Blob>((r) => c.toBlob((b) => r(b as Blob), 'image/png'))
    const dt = new DataTransfer()
    dt.items.add(new File([blob], 'Screenshot.png', { type: 'image/png' }))
    document.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }))
  })
  await expect
    .poll(async () => (await layers(page)).filter((l) => l.name === 'Screenshot' && l.tag === 'img'))
    .toEqual([{ tag: 'img', name: 'Screenshot', root: frame, kind: 'el' }])

  await page.evaluate(() => {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" onload="alert(1)"><script>alert(2)</script><circle cx="12" cy="12" r="10" fill="#e0b33c"/></svg>`
    const dt = new DataTransfer()
    dt.items.add(new File([svg], 'sun.svg', { type: 'image/svg+xml' }))
    document.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }))
  })
  // An SVG is one layer that holds its markup, cleaned: no scripts, no event handlers.
  const svg = async () =>
    page.evaluate(
      () =>
        [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()].find(
          (n) => n.kind === 'svg' && n.name === 'sun',
        )?.svg ?? '',
    )
  await expect.poll(svg).toContain('<circle')
  expect(await svg()).not.toMatch(/script|onload|alert/)
})

test('a dropped picture is offered as a layer and lands where it was dropped', async ({ page }) => {
  await open(page)
  await page.evaluate(async () => {
    const c = document.createElement('canvas')
    c.width = 60
    c.height = 40
    const blob = await new Promise<Blob>((r) => c.toBlob((b) => r(b as Blob), 'image/png'))
    const dt = new DataTransfer()
    dt.items.add(new File([blob], 'badge.png', { type: 'image/png' }))
    const canvas = document.querySelector('[aria-label="Canvas"]') as HTMLElement
    const r = canvas.getBoundingClientRect()
    // Far to the right of the page's frames: empty canvas.
    const at = { clientX: r.right - 60, clientY: r.bottom - 120, bubbles: true, cancelable: true, dataTransfer: dt }
    canvas.dispatchEvent(new DragEvent('dragover', at))
    canvas.dispatchEvent(new DragEvent('drop', at))
  })
  const card = page.getByRole('dialog', { name: 'Extract a taste' })
  await expect(card).toContainText('Place it as a layer')
  await card.getByRole('button', { name: 'Place on canvas' }).click()
  await expect(card).toBeHidden()
  // On empty canvas the picture gets a frame of its own, named after the file.
  await expect
    .poll(async () => (await layers(page)).filter((l) => l.kind === 'frame' && l.name === 'badge').length)
    .toBe(1)
})

test('the web page dialog explains itself and only takes an address', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: 'Import', exact: true }).click()
  await page.getByRole('menuitem', { name: /Web page/ }).click()
  const dialog = page.getByRole('dialog', { name: 'Import a web page' })
  await expect(dialog).toContainText('hidden window')
  const go = dialog.getByRole('button', { name: 'Import page' })
  await expect(go).toBeDisabled()
  const field = dialog.getByRole('textbox', { name: 'Address' })
  await expect(field).toBeFocused()
  await field.fill('not an address')
  await expect(go).toBeDisabled()
  await field.fill('example.com/pricing')
  // Outside the desktop app the reader is not there; the footer says so.
  await expect(dialog).toContainText('Import needs the desktop app')
  await dialog.getByRole('radio', { name: 'Phone' }).click()
  await expect(dialog).toContainText('390 px')
  const axe = await new AxeBuilder({ page }).include('[data-web-import]').analyze()
  expect(axe.violations.map((v) => v.id)).toEqual([])
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
})

const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

test('screens: the import menu in all four appearances', async ({ page }) => {
  test.skip(!process.env.SCREENS, 'screenshots only')
  for (const [theme, material] of COMBOS) {
    await page.goto(`/?theme=${theme}&material=${material}`)
    await page.getByRole('button', { name: 'Import' }).click()
    const menu = page.getByRole('menu')
    await expect(menu.getByText('Figma, .pen or .sketch…')).toBeVisible()
    await page.waitForTimeout(350)
    const box = await menu.boundingBox()
    if (box)
      await page.screenshot({
        path: `docs/screens/13-import-export/import-menu-${theme}-${material}.png`,
        clip: { x: box.x - 16, y: box.y - 16, width: box.width + 32, height: box.height + 32 },
      })
    await page.keyboard.press('Escape')
  }
})
