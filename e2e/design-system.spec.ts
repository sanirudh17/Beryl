// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 10: the design system (D-156): tokens with light and dark values reach the frames, the
 * OKLCH picker adds a colour as a token, frames record their screen and theme, text styles, and
 * themes copied between projects. Screens go to docs/screens/10-design-system/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '10-design-system'

type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        project: { id: string } | null
        nodes: Map<string, { id: string; name?: string | null; kind: string; tag: string; link?: [string, string][] }>
      }
    }
    useSel: { getState: () => { set: (ids: string[]) => void } }
    designApi: {
      putToken: (project: string, t: object) => Promise<unknown>
      copyTheme: (project: string) => Promise<string>
      pasteTheme: (project: string, text: string, replace: boolean) => Promise<string[]>
    }
    useDesign: { getState: () => { load: (p: string) => Promise<unknown> } }
  }
}

async function open(page: Page, query = '') {
  await page.goto(`/?${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(500)
}

/** The id of the first layer matching a predicate in the preview document. */
async function find(page: Page, what: 'frame' | 'h1') {
  return page.evaluate((w) => {
    const { nodes } = (window as unknown as W).__beryl.useDoc.getState()
    for (const n of nodes.values()) {
      if (w === 'frame' && n.kind === 'frame' && n.name === 'Home — Desktop') return n.id
      if (w === 'h1' && n.tag === 'h1') return n.id
    }
    return ''
  }, what)
}

async function select(page: Page, id: string) {
  await page.evaluate((i) => (window as unknown as W).__beryl.useSel.getState().set([i]), id)
}

/** A computed style inside the Home frame's iframe. */
async function inFrame(page: Page, selector: string, prop: string) {
  const frame = page.frameLocator('iframe').first()
  return frame
    .locator(selector)
    .first()
    .evaluate((el, p) => getComputedStyle(el).getPropertyValue(p), prop)
}

test('a token added in the inspector paints frames, with its dark value in a dark frame (D-156)', async ({ page }) => {
  await open(page)
  // Nothing selected: the inspector is the design system.
  const panel = page.locator('[data-system-panel]')
  await expect(panel.getByText('Tokens', { exact: true })).toBeVisible()
  await panel.getByRole('button', { name: 'Add a token' }).click()
  const editor = page.locator('[data-token-editor]')
  await editor.getByLabel('Token name').fill('ink-strong')
  await editor.getByRole('checkbox').check()
  await editor.getByLabel('Light value').fill('#123456')
  await editor.getByLabel('Dark value').fill('#abcdef')
  await editor.getByRole('button', { name: 'Add' }).click()
  await expect(panel.locator('[data-token="ink-strong"]')).toBeVisible()

  // A bad value is refused with a reason.
  await panel.getByRole('button', { name: 'Add a token' }).click()
  await editor.getByLabel('Token name').fill('Bad Name')
  await editor.getByLabel('Value', { exact: true }).fill('#fff')
  await editor.getByRole('button', { name: 'Add' }).click()
  await expect(editor.getByRole('alert')).toContainText('not a token name')
  await editor.getByRole('button', { name: 'Cancel' }).click()

  // Use it on the headline: the frame paints the token's light value.
  const h1 = await find(page, 'h1')
  await select(page, h1)
  const text = page.locator('section').filter({ hasText: /^Text/ }).first()
  await page.getByRole('button', { name: 'Color colour' }).click()
  const picker = page.locator('[data-color-picker]')
  await expect(picker).toBeVisible()
  await picker.getByRole('button', { name: 'Use token ink-strong' }).click()
  await expect(page.locator('.token-chip', { hasText: 'ink-strong' }).first()).toBeVisible()
  await expect.poll(() => inFrame(page, 'h1', 'color')).toBe('rgb(18, 52, 86)')
  void text

  // The frame goes dark: the same layer now shows the token's dark value.
  const frame = await find(page, 'frame')
  await page.keyboard.press('Escape')
  await select(page, frame)
  await page.getByRole('radio', { name: 'Dark' }).click()
  await expect.poll(() => inFrame(page, 'h1', 'color')).toBe('rgb(171, 205, 239)')
  const link = await page.evaluate(
    (id) => (window as unknown as W).__beryl.useDoc.getState().nodes.get(id)?.link,
    frame,
  )
  expect(link).toContainEqual(['theme', 'dark'])
})

test('the OKLCH picker adds the colour being picked as a token and applies it (D-156)', async ({ page }) => {
  await open(page)
  const h1 = await find(page, 'h1')
  await select(page, h1)
  await page.getByRole('button', { name: 'Color colour' }).click()
  const picker = page.locator('[data-color-picker]')
  // Type an OKLCH colour, switch formats, and keep it.
  await picker.getByRole('radio', { name: 'OKLCH' }).click()
  const value = picker.getByLabel('Color value')
  await value.fill('oklch(0.55 0.2 145)')
  await value.press('Enter')
  await expect(value).toHaveValue('oklch(0.55 0.2 145)')
  // The plane moves with the keyboard.
  await picker.getByRole('slider', { name: /lightness and chroma/ }).focus()
  await page.keyboard.press('ArrowUp')
  await expect(value).toHaveValue('oklch(0.56 0.2 145)')
  await picker.getByRole('button', { name: 'Add as token' }).click()
  await picker.getByLabel('Token name').fill('brand-green')
  await picker.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(page.locator('.token-chip', { hasText: 'brand-green' }).first()).toBeVisible()
  await expect.poll(() => inFrame(page, 'h1', 'color')).toMatch(/^(rgb|oklch|color)\(/)
  const declared = await page.evaluate(() => {
    const { nodes } = (window as unknown as W).__beryl.useDoc.getState()
    for (const n of nodes.values()) if (n.tag === 'h1') return (n as unknown as { style: [string, string][] }).style
    return []
  })
  expect(declared).toContainEqual(['color', 'var(--brand-green)'])
})

test('frames record their screen; text styles apply font and tracking together; themes copy across (D-156)', async ({
  page,
}) => {
  await open(page)
  const project = await page.evaluate(() => (window as unknown as W).__beryl.useDoc.getState().project?.id ?? '')
  await page.evaluate(async (p) => {
    const w = (window as unknown as W).__beryl
    await w.designApi.putToken(p, {
      name: 'type-display',
      kind: 'typography',
      typography: { family: 'Inter', size: '44px', weight: '600', lineHeight: '1.05', tracking: '-0.03em' },
    })
    await w.useDesign.getState().load(p)
  }, project)

  const frame = await find(page, 'frame')
  await select(page, frame)
  await page.getByRole('button', { name: /^Screen:/ }).click()
  await page.getByRole('menuitemradio', { name: /Tablet/ }).click()
  await expect(page.getByLabel('W', { exact: true })).toHaveValue('834')
  const link = await page.evaluate(
    (id) => (window as unknown as W).__beryl.useDoc.getState().nodes.get(id)?.link,
    frame,
  )
  expect(link).toContainEqual(['screen', 'tablet'])

  const h1 = await find(page, 'h1')
  await select(page, h1)
  await page.getByRole('button', { name: /^Text style:/ }).click()
  await page.getByRole('menuitemradio', { name: /type-display/ }).click()
  await expect.poll(() => inFrame(page, 'h1', 'font-size')).toBe('44px')
  await expect.poll(() => inFrame(page, 'h1', 'letter-spacing')).toBe('-1.32px')

  // Copy this project's theme and paste it into a fresh one.
  const theme = await page.evaluate((p) => (window as unknown as W).__beryl.designApi.copyTheme(p), project)
  expect(JSON.parse(theme).kind).toBe('beryl-theme')
  const other = await page.evaluate(async (t) => {
    const w = (window as unknown as W).__beryl
    await w.designApi.putToken('other', { name: 'old', kind: 'color', light: '#000' })
    const removed = await w.designApi.pasteTheme('other', t, true)
    return removed
  }, theme)
  expect(other).toEqual(['old'])
  await expect(
    page.evaluate(() => (window as unknown as W).__beryl.designApi.pasteTheme('other', '{"kind":"x"}', false)),
  ).rejects.toThrow('not a Beryl theme')
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`design system screens: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS, 'screens only')
    await open(page, `theme=${theme}&material=${material}`)
    const project = await page.evaluate(() => (window as unknown as W).__beryl.useDoc.getState().project?.id ?? '')
    await page.evaluate(async (p) => {
      const w = (window as unknown as W).__beryl
      const put = (t: object) => w.designApi.putToken(p, t)
      await put({ name: 'ground', kind: 'color', light: '#f7f8fa', dark: '#0e1116', group: 'Surface' })
      await put({ name: 'panel', kind: 'color', light: '#ffffff', dark: '#161a21', group: 'Surface' })
      await put({ name: 'ink', kind: 'color', light: '#0f1d2b', dark: '#e9eef3', group: 'Ink' })
      await put({ name: 'ink-soft', kind: 'color', light: '#4a5866', dark: '#9fb0bf', group: 'Ink' })
      await put({ name: 'accent', kind: 'color', light: 'oklch(0.55 0.14 235)', group: 'Brand' })
      await put({ name: 'radius-card', kind: 'dimension', light: '14px' })
      await put({ name: 'space-section', kind: 'dimension', light: '56px' })
      await put({
        name: 'type-display',
        kind: 'typography',
        typography: { family: 'Inter', size: '60px', weight: '600', lineHeight: '1.04', tracking: '-0.035em' },
      })
      await put({
        name: 'type-body',
        kind: 'typography',
        typography: { family: 'Inter', size: '18px', weight: '400', lineHeight: '1.55', tracking: '' },
      })
      await w.useDesign.getState().load(p)
    }, project)
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/tokens-${theme}-${material}.png` })
    const h1 = await find(page, 'h1')
    await select(page, h1)
    await page.getByRole('button', { name: 'Color colour' }).click()
    await expect(page.locator('[data-color-picker]')).toBeVisible()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/picker-${theme}-${material}.png` })
  })
}
