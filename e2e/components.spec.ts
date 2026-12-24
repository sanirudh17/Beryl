// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 10: components (D-158): a layer becomes a main (Ctrl+Alt+K), instances follow it and keep
 * their overrides, a variant property and a state captured from an instance, a working switch
 * tried live, and the Assets panel placing a component. Screens go to
 * docs/screens/10-design-system/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '10-design-system'

type N = {
  id: string
  name?: string | null
  kind: string
  parent: string | null
  style: [string, string][]
  link?: [string, string][]
  text: { text: string }[]
}
type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        project: { id: string } | null
        pageId: string
        nodes: Map<string, N>
        ops: (frame: string, ops: object[]) => Promise<unknown>
      }
    }
    useSel: { getState: () => { set: (ids: string[]) => void; ids: string[] } }
    useDesign: {
      getState: () => {
        byProject: Record<
          string,
          { css: string; components: { id: string; name: string; states: { state: string }[] }[] }
        >
      }
    }
  }
}

async function open(page: Page, query = '') {
  await page.goto(`/?${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
}

/** The ids of the first Card and the Home frame. */
const ids = (page: Page) =>
  page.evaluate(() => {
    const { nodes } = (window as unknown as W).__beryl.useDoc.getState()
    const all = [...nodes.values()]
    const frame = all.find((n) => n.kind === 'frame' && n.name === 'Home — Desktop')?.id ?? ''
    const card = all.find((n) => n.name === 'Card')?.id ?? ''
    return { frame, card }
  })

const node = (page: Page, id: string) =>
  page.evaluate((i) => (window as unknown as W).__beryl.useDoc.getState().nodes.get(i), id)

const style = async (page: Page, id: string, k: string) => (await node(page, id))?.style.find(([n]) => n === k)?.[1]

const instancesOf = (page: Page, main: string) =>
  page.evaluate((m) => {
    const { nodes } = (window as unknown as W).__beryl.useDoc.getState()
    const cid = nodes.get(m)?.link?.find(([k]) => k === 'component')?.[1]
    return [...nodes.values()].filter((n) => n.link?.some(([k, v]) => k === 'instance' && v === cid)).map((n) => n.id)
  }, main)

const ops = (page: Page, frame: string, list: object[]) =>
  page.evaluate(([f, o]) => (window as unknown as W).__beryl.useDoc.getState().ops(f as string, o as object[]), [
    frame,
    list,
  ] as const)

const select = (page: Page, id: string) =>
  page.evaluate((i) => (window as unknown as W).__beryl.useSel.getState().set([i]), id)

/** Makes the first Card a component and places one instance beside it. */
async function makeCard(page: Page) {
  const { frame, card } = await ids(page)
  await select(page, card)
  await page.keyboard.press('Control+Alt+k')
  await expect(page.locator('[data-main-component]')).toBeVisible()
  await page.getByRole('button', { name: 'Place an instance' }).click()
  await expect(page.locator('[data-instance]')).toBeVisible()
  const [inst] = await instancesOf(page, card)
  return { frame, card, inst: inst as string }
}

test('a layer becomes a component; its instance follows the main and keeps its overrides (D-158)', async ({ page }) => {
  await open(page)
  const { frame, card, inst } = await makeCard(page)
  await expect(page.getByRole('treeitem', { name: /Card/ }).first()).toBeVisible()
  expect(await style(page, inst, 'background')).toBe('#f3f6f8')
  expect(await style(page, inst, 'flex')).toBe('1')

  // The main changes; the instance follows.
  await ops(page, frame, [{ op: 'set_styles', id: card, styles: { background: '#e8f1ff' } }])
  await expect.poll(() => style(page, inst, 'background')).toBe('#e8f1ff')
  // The instance changes its own padding; a later main change to padding leaves it.
  await ops(page, frame, [{ op: 'set_styles', id: inst, styles: { padding: '32px' } }])
  await ops(page, frame, [{ op: 'set_styles', id: card, styles: { padding: '12px' } }])
  expect(await style(page, inst, 'padding')).toBe('32px')
  await select(page, inst)
  await expect(page.locator('[data-overrides="1"]')).toContainText('1 override')
  await page.locator('[data-overrides]').getByRole('button', { name: 'Reset' }).click()
  await expect.poll(() => style(page, inst, 'padding')).toBe('12px')

  // Duplicating the main makes another instance.
  await ops(page, frame, [{ op: 'duplicate', id: card }])
  await expect.poll(async () => (await instancesOf(page, card)).length).toBe(2)
})

test('a variant property, a state captured from an instance, and a switch tried live', async ({ page }) => {
  await open(page)
  const { frame, card, inst } = await makeCard(page)
  await select(page, card)
  // Tone: plain, accent.
  await page.getByRole('button', { name: 'Add a property' }).click()
  const form = page.locator('[data-add-prop]')
  await form.getByRole('textbox', { name: 'Property name' }).fill('Tone')
  await form.getByRole('textbox', { name: 'Values' }).fill('plain, accent')
  await form.getByRole('button', { name: 'Add' }).click()
  await expect(page.locator('[data-props]')).toContainText('plain · accent')
  await page.getByRole('button', { name: 'Behaviour: None' }).click()
  await page.getByRole('menuitemradio', { name: 'Switch' }).click()

  // The instance takes Tone=accent, is restyled by hand, and that becomes the accent variant.
  await select(page, inst)
  await page.getByRole('button', { name: 'Tone: plain' }).click()
  await page.getByRole('menuitemradio', { name: 'accent' }).click()
  await ops(page, frame, [{ op: 'set_styles', id: inst, styles: { background: '#0b5cff' } }])
  await page.getByRole('button', { name: 'Save as accent' }).click()
  await expect(page.locator('[data-overrides="0"]')).toBeVisible()
  expect(await style(page, inst, 'background')).toBe('#0b5cff')
  // The main is untouched.
  expect(await style(page, card, 'background')).toBe('#f3f6f8')

  // A checked state from an override.
  await ops(page, frame, [{ op: 'set_styles', id: inst, styles: { outline: '3px solid #ffb703' } }])
  await page.getByRole('button', { name: 'Save as state: Save as state…' }).click()
  await page.getByRole('menuitemradio', { name: /^checked/ }).click()
  await expect
    .poll(() =>
      page.evaluate(() => {
        const w = (window as unknown as W).__beryl
        const p = w.useDoc.getState().project?.id ?? ''
        return w.useDesign.getState().byProject[p]?.css ?? ''
      }),
    )
    .toContain('[data-b-state="checked"]{outline:3px solid #ffb703 !important}')

  // Live: a click on the switch checks it, in the frame.
  await page.getByRole('button', { name: 'Try it live' }).click()
  const el = page.frameLocator('iframe').first().locator(`[data-b-id="${inst}"]`)
  await expect(el).toHaveAttribute('role', 'switch')
  await expect(el).toHaveAttribute('aria-checked', 'false')
  await el.click()
  await expect(el).toHaveAttribute('aria-checked', 'true')
  expect(await el.evaluate((e) => getComputedStyle(e).outlineColor)).toBe('rgb(255, 183, 3)')
})

test('the Assets panel places a component into the selected frame', async ({ page }) => {
  await open(page)
  const { frame, card } = await makeCard(page)
  await select(page, frame)
  await page.getByRole('tab', { name: 'Assets' }).click()
  await expect(page.locator('[data-component-assets]')).toBeVisible()
  await page.getByRole('button', { name: 'Place Card' }).click()
  await expect.poll(async () => (await instancesOf(page, card)).length).toBe(2)
  const placed = await page.evaluate(() => (window as unknown as W).__beryl.useSel.getState().ids[0])
  expect((await node(page, placed as string))?.parent).toBe(frame)
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`component screens: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS, 'screens only')
    await open(page, `theme=${theme}&material=${material}`)
    const { card, inst } = await makeCard(page)
    await select(page, card)
    await page.getByRole('button', { name: 'Add a property' }).click()
    const form = page.locator('[data-add-prop]')
    await form.getByRole('textbox', { name: 'Property name' }).fill('Tone')
    await form.getByRole('textbox', { name: 'Values' }).fill('plain, accent')
    await form.getByRole('button', { name: 'Add' }).click()
    await page.waitForTimeout(200)
    await page.screenshot({ path: `docs/screens/${STEP}/component-main-${theme}-${material}.png` })
    await select(page, inst)
    await page.waitForTimeout(250)
    await page.screenshot({ path: `docs/screens/${STEP}/component-instance-${theme}-${material}.png` })
    await page.getByRole('tab', { name: 'Assets' }).click()
    await page.waitForTimeout(600)
    await page.screenshot({ path: `docs/screens/${STEP}/component-assets-${theme}-${material}.png` })
  })
}

test('a slider and a colour property drive a layer through a CSS variable (D-257)', async ({ page }) => {
  await open(page)
  const { card, inst } = await makeCard(page)
  const add = async (kind: string, name: string) => {
    await select(page, card)
    await page.getByRole('button', { name: 'Add a property' }).click()
    const form = page.locator('[data-add-prop]')
    await form.getByRole('button', { name: /^Property kind/ }).click()
    await page
      .getByRole('menuitemradio', { name: kind })
      .or(page.getByRole('menuitem', { name: kind }))
      .click()
    await form.getByLabel('Property name').fill(name)
    await expect(form.getByRole('button', { name: 'Add', exact: true })).toBeDisabled()
    await form.getByRole('button', { name: /^Acts on/ }).click()
    await page
      .getByRole('menuitemradio', { name: /^Card/ })
      .or(page.getByRole('menuitem', { name: /^Card/ }))
      .first()
      .click()
    await form.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(form).toHaveCount(0)
  }
  await add('Slider', 'Roundness')
  await add('Colour', 'Surface tone')
  // Adding a property keeps the look: its default is what the layer showed.
  await expect.poll(() => style(page, card, 'background')).toBe('var(--surface-tone)')
  expect(await style(page, inst, '--surface-tone')).toBe('#f3f6f8')
  await expect.poll(() => style(page, card, 'border-radius')).toBe('var(--roundness)')
  await expect.poll(() => style(page, inst, 'border-radius')).toBe('var(--roundness)')
  const was = await style(page, inst, '--roundness')
  expect(was).toMatch(/^\d+px$/)

  await select(page, inst)
  const thumb = page.getByRole('slider', { name: 'Roundness' })
  await thumb.focus()
  await page.keyboard.press('ArrowRight')
  await expect.poll(() => style(page, inst, '--roundness')).toBe(`${Number.parseInt(was as string, 10) + 1}px`)
  await page.getByLabel('Roundness value').fill('999')
  await page.keyboard.press('Enter')
  await expect.poll(() => style(page, inst, '--roundness')).toBe('40px')
  // The main keeps its default.
  expect(await style(page, card, '--roundness')).toBe(was)
  await expect(page.getByLabel('Surface tone', { exact: true }).first()).toBeVisible()
  if (process.env.SCREENS) await page.screenshot({ path: 'docs/screens/10-design-system/dials.png' })
})
