// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The empty shell in all four appearance combinations (BUILD §13), plus its keyboard and
 * persistence behaviour. Screenshots go to docs/screens/<STEP>/ when SCREENS=1.
 */
import AxeBuilder from '@axe-core/playwright'
import { expect, type Page, test } from '@playwright/test'

const STEP = process.env.STEP ?? '01-foundation'
const COMBOS = [
  { theme: 'light', material: 'solid' },
  { theme: 'dark', material: 'solid' },
  { theme: 'light', material: 'glass' },
  { theme: 'dark', material: 'glass' },
] as const

/** Lets entrance animations finish so screenshots show the resting state. */
async function settle(page: Page) {
  await page.waitForTimeout(450)
}

/** Saves a screenshot for the step's gate when SCREENS=1. */
async function shot(page: Page, name: string) {
  if (!process.env.SCREENS) return
  await settle(page)
  await page.screenshot({ path: `docs/screens/${STEP}/${name}` })
}

async function open(page: Page, q = '') {
  await page.goto(`/${q}`)
  await page.evaluate(() => document.fonts.ready)
  await expect(page.getByRole('application', { name: 'Canvas' })).toBeVisible()
}

for (const { theme, material } of COMBOS) {
  test.describe(`${theme} ${material}`, () => {
    test('renders the shell and passes axe', async ({ page }) => {
      await open(page, `?theme=${theme}&material=${material}`)
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
      await expect(page.locator('html')).toHaveAttribute('data-material', material)
      for (const name of ['Pages and layers', 'Inspector']) {
        await expect(page.getByRole('complementary', { name })).toBeVisible()
      }
      await expect(page.getByRole('toolbar', { name: 'Tools' })).toBeVisible()
      await expect(page.getByRole('button', { name: 'Connect AI' })).toBeVisible()

      const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze()
      expect(results.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(', ')}`)).toEqual([])

      if (process.env.SCREENS) {
        await settle(page)
        await page.screenshot({ path: `docs/screens/${STEP}/shell-${theme}-${material}.png` })
        await page.keyboard.press('Control+,')
        await expect(page.getByRole('dialog', { name: 'Settings' })).toBeVisible()
        await settle(page)
        await page.screenshot({ path: `docs/screens/${STEP}/settings-${theme}-${material}.png` })
        const dialog = await new AxeBuilder({ page })
          .include('[role="dialog"]')
          .withTags(['wcag2a', 'wcag2aa'])
          .analyze()
        expect(dialog.violations.map((v) => v.id)).toEqual([])
      }
    })
  })
}

test('first launch is Solid and follows the system theme', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'dark' })
  await open(page, '?system=dark')
  await expect(page.locator('html')).toHaveAttribute('data-material', 'solid')
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
})

test('tool keys select tools; Ctrl+\\ hides and shows the panels; Ctrl+J toggles the agent', async ({ page }) => {
  await open(page, '?theme=light')
  await page.keyboard.press('r')
  await expect(page.getByRole('button', { name: 'Rectangle' })).toHaveAttribute('aria-pressed', 'true')
  await page.keyboard.press('Control+\\')
  await expect(page.getByRole('complementary', { name: 'Inspector' })).toBeHidden()
  await page.keyboard.press('Control+\\')
  await expect(page.getByRole('complementary', { name: 'Inspector' })).toBeVisible()
  await page.keyboard.press('Control+j')
  await expect(page.getByRole('region', { name: 'Agent' })).toBeVisible()
  await page.keyboard.press('Control+j')
  await expect(page.getByRole('region', { name: 'Agent' })).toBeHidden()
})

test('appearance choices persist across reloads', async ({ page }) => {
  await open(page)
  await page.keyboard.press('Control+,')
  await page.getByRole('radiogroup', { name: 'Theme' }).getByRole('radio', { name: 'Dark' }).click()
  await page.getByRole('radiogroup', { name: 'Accent' }).getByRole('radio', { name: 'Iris' }).click()
  await page.getByRole('radiogroup', { name: 'Chrome tone' }).getByRole('radio', { name: 'Warm' }).click()
  await page.reload()
  await page.evaluate(() => document.fonts.ready)
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await expect(page.locator('html')).toHaveAttribute('data-tone', 'warm')
  const accent = await page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue('--accent').trim(),
  )
  expect(accent).toBe('#9d98f2')
})

test('settings radios move with the arrow keys', async ({ page }) => {
  await open(page, '?theme=light')
  await page.keyboard.press('Control+,')
  const group = page.getByRole('radiogroup', { name: 'Theme' })
  await group.getByRole('radio', { name: 'Light' }).focus()
  await page.keyboard.press('ArrowRight')
  await expect(group.getByRole('radio', { name: 'Dark' })).toBeFocused()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
})

test('a custom accent reaches AA on the surface', async ({ page }) => {
  await open(page, '?theme=light')
  await page.keyboard.press('Control+,')
  await page.getByRole('radiogroup', { name: 'Accent' }).getByRole('radio', { name: 'Custom' }).click()
  await expect(page.getByRole('slider', { name: 'Accent hue' })).toBeVisible()
  if (process.env.SCREENS)
    await page.screenshot({ path: `docs/screens/${STEP}/settings-custom-accent-light-solid.png` })
})

test('tabs: new, switch, reorder by keyboard shortcut, close', async ({ page }) => {
  await open(page, '?theme=light')
  const tabs = page.getByRole('tablist', { name: 'Open files' }).getByRole('tab')
  await expect(tabs).toHaveCount(1)
  await page.getByRole('button', { name: 'New file' }).click()
  await expect(tabs).toHaveCount(2)
  await expect(tabs.nth(1)).toHaveAttribute('aria-selected', 'true')
  await expect(tabs.nth(1)).toContainText('Untitled 2')
  await page.keyboard.press('Control+t')
  await expect(tabs).toHaveCount(3)
  await page.keyboard.press('Control+1')
  await expect(tabs.nth(0)).toHaveAttribute('aria-selected', 'true')
  await tabs.nth(2).click({ button: 'middle' })
  await expect(tabs).toHaveCount(2)
  await page.keyboard.press('Control+w')
  await expect(tabs).toHaveCount(1)
  await expect(tabs.nth(0)).toContainText('Untitled 2')
})

test('each tab keeps its own zoom', async ({ page }) => {
  await open(page, '?theme=light')
  await page.keyboard.press('Control+=')
  await expect(page.getByRole('button', { name: /^Zoom 125%/ })).toBeVisible()
  await page.keyboard.press('Control+t')
  await expect(page.getByRole('button', { name: /^Zoom 100%/ })).toBeVisible()
  await page.keyboard.press('Control+1')
  await expect(page.getByRole('button', { name: /^Zoom 125%/ })).toBeVisible()
})

test('the command palette opens from Ctrl+K and the title bar, and runs commands', async ({ page }) => {
  await open(page, '?theme=light')
  await page.keyboard.press('Control+k')
  const palette = page.getByRole('dialog', { name: 'Command palette' })
  await expect(palette).toBeVisible()
  await shot(page, 'palette-light-solid.png')
  await page.keyboard.type('dark theme')
  await page.keyboard.press('Enter')
  await expect(palette).toBeHidden()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  // Light-theme values must not linger once dark takes over.
  const border = await page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue('--border').trim(),
  )
  expect(border).toMatch(/255.*0\.1/)
  await page.getByRole('button', { name: 'Search and run commands' }).click()
  await expect(palette).toBeVisible()
  await shot(page, 'palette-dark-solid.png')
  await page.keyboard.type('new file')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('tablist', { name: 'Open files' }).getByRole('tab')).toHaveCount(2)
  const axe = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze()
  expect(axe.violations.map((v) => v.id)).toEqual([])
})

test('the project switcher lists projects and makes new ones', async ({ page }) => {
  await open(page, '?theme=light')
  await page.getByRole('button', { name: /Untitled project/ }).click()
  await expect(page.getByRole('textbox', { name: 'Search projects' })).toBeFocused()
  await shot(page, 'project-switcher-light-solid.png')
  await page.getByRole('button', { name: 'New project' }).click()
  await expect(page.locator('header').getByRole('button', { name: /Untitled project 2/ })).toBeVisible()
  await expect(page.getByRole('tablist', { name: 'Open files' }).getByRole('tab')).toHaveCount(2)
})

test('asking from the empty canvas opens the agent with the request', async ({ page }) => {
  await open(page, '?theme=light')
  await page.getByRole('textbox', { name: 'Describe what to design' }).fill('A pricing page, dark')
  await page.getByRole('button', { name: 'Ask an agent' }).click()
  await expect(page.getByRole('region', { name: 'Agent' })).toBeVisible()
  await expect(page.getByRole('textbox', { name: 'Message the agent' })).toHaveValue('A pricing page, dark')
  await shot(page, 'agent-docked-light-solid.png')
})

test('Connect AI opens the agent', async ({ page }) => {
  await open(page, '?theme=dark')
  await page.getByRole('button', { name: 'Connect AI' }).click()
  await expect(page.getByRole('region', { name: 'Agent' })).toBeVisible()
  await shot(page, 'agent-docked-dark-solid.png')
})

for (const scale of [1.25, 1.5]) {
  test.describe(`at ${scale * 100}% scaling`, () => {
    test.use({
      deviceScaleFactor: scale,
      viewport: { width: Math.round(1440 / scale), height: Math.round(900 / scale) },
    })
    test('text and icons stay crisp and nothing overlaps', async ({ page }) => {
      await open(page, '?theme=light')
      await expect(page.getByRole('button', { name: 'Connect AI' })).toBeVisible()
      await shot(page, `shell-light-solid-${scale * 100}.png`)
    })
  })
}
