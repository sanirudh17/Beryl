// SPDX-License-Identifier: AGPL-3.0-only
import { expect, type Page, test } from '@playwright/test'

/**
 * Settings → Library (D-200): what agents installed, by kind; Remove asks inline; the paste box
 * hands the paste to the dock's agent. Screens in the four appearances with SCREENS=1.
 */
const STEP = '17-library'

const item = (kind: string, slug: string, name: string, summary: string, source: string, license: string) => ({
  id: `${kind}:${slug}`,
  kind,
  slug,
  name,
  summary,
  source,
  commit: 'ad10159',
  license,
  files: [`${slug}/SKILL.md`],
  triggers: [],
  installed: Date.UTC(2026, 11, 11),
  updated: Date.UTC(2026, 11, 11),
})

const SEED = [
  item(
    'skill',
    'extract-taste',
    'extract-taste',
    'Turn any visual reference into a canvas of its taste in real code.',
    'https://github.com/ibelick/skills/tree/ad10159/skills/extract-taste',
    'MIT',
  ),
  item(
    'skill',
    'make-interfaces-feel-better',
    'make-interfaces-feel-better',
    'Details that make an interface feel right: optical alignment, motion, states.',
    'https://github.com/jakubkrehel/make-interfaces-feel-better',
    'MIT',
  ),
  item(
    'font',
    'inter-display',
    'Inter Display',
    'Inter Display · 2 faces (100 900, 100 900)',
    'https://github.com/rsms/inter',
    'OFL-1.1',
  ),
  item(
    'icons',
    'iconoir',
    'iconoir',
    '1,671 icons from https://github.com/iconoir-icons/iconoir',
    'https://github.com/iconoir-icons/iconoir',
    'MIT',
  ),
  item('kit', 'bklit-charts', 'Bklit charts', '6 patterns from https://bklit.com', 'https://bklit.com', 'MIT'),
]

async function openLibrary(page: Page, query = '', seed = SEED) {
  await page.addInitScript((s) => {
    ;(window as unknown as { __berylLibrary: unknown }).__berylLibrary = s
  }, seed)
  await page.goto(`/?agents${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.evaluate(() =>
    (
      window as unknown as { __beryl: { useUi: { getState: () => { openSettings: (s: string) => void } } } }
    ).__beryl.useUi
      .getState()
      .openSettings('library'),
  )
  const dialog = page.getByRole('dialog', { name: 'Settings' })
  await expect(dialog.getByRole('heading', { name: 'Library', exact: true })).toBeVisible()
  return dialog
}

test('lists the library by kind, and Remove asks first', async ({ page }) => {
  const d = await openLibrary(page)
  await expect(d.getByText('Skills · 2')).toBeVisible()
  await expect(d.getByText('Fonts · 1')).toBeVisible()
  await expect(d.getByText('Icon sets · 1')).toBeVisible()
  await expect(d.getByText('Kits · 1')).toBeVisible()
  await expect(d.getByText('No styles, references yet.')).toBeVisible()
  await expect(d.getByText('github.com/ibelick/skills/skills/extract-taste')).toBeVisible()
  // A kit is made of captures: it is recaptured, not updated.
  await expect(d.getByRole('button', { name: 'Update Bklit charts' })).toHaveCount(0)
  await expect(d.getByRole('button', { name: 'Update iconoir' })).toBeVisible()

  await d.getByRole('button', { name: 'Remove Inter Display' }).click()
  await expect(d.getByText('Remove? Projects keep fonts they use')).toBeVisible()
  await d.getByRole('button', { name: 'Cancel' }).click()
  await expect(d.getByText('Inter Display', { exact: true })).toBeVisible()
  await d.getByRole('button', { name: 'Remove Inter Display' }).click()
  await d.getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(d.getByText('Inter Display', { exact: true })).toHaveCount(0)
  await expect(d.getByText('Fonts · 1')).toHaveCount(0)
})

test('an empty library says how to fill it', async ({ page }) => {
  const d = await openLibrary(page, '', [])
  await expect(d.getByText(/Nothing yet\. Paste a skill/)).toBeVisible()
})

test('the paste box hands the paste to the dock, or copies it for another agent', async ({ page }) => {
  const d = await openLibrary(page)
  const box = d.getByRole('textbox', { name: 'Paste to install' })
  const install = d.getByRole('button', { name: 'Install with agent' })
  await expect(install).toBeDisabled()
  await box.fill('github.com/ibelick/skills')
  await expect(d.getByRole('button', { name: 'Copy for any agent' })).toBeEnabled()
  await box.fill('')

  // The request goes to the dock's composer and is sent with the dock's agent.
  const d2 = d
  await d2.getByRole('textbox', { name: 'Paste to install' }).fill('github.com/ibelick/skills\nhttps://bklit.com')
  await d2.getByRole('button', { name: 'Install with agent' }).click()
  await expect(page.getByRole('dialog', { name: 'Settings' })).toHaveCount(0)
  const sent = await page.waitForFunction(() => {
    const w = window as unknown as {
      __beryl: {
        useAgentSession: {
          getState: () => { threads: Record<string, { messages: { text?: string }[]; queued?: { text: string }[] }> }
        }
      }
    }
    const threads = Object.values(w.__beryl.useAgentSession.getState().threads ?? {})
    const texts = threads.flatMap((t) => [
      ...(t.messages ?? []).map((m) => m.text ?? ''),
      ...(t.queued ?? []).map((q) => q.text),
    ])
    return texts.find((t) => t.includes('Install these into my Beryl library')) ?? null
  })
  expect(await sent.jsonValue()).toContain('https://bklit.com')
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`screen: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS)
    const d = await openLibrary(page, `&theme=${theme}&material=${material}`)
    await d.getByRole('textbox', { name: 'Paste to install' }).fill('github.com/ibelick/skills\nhttps://bklit.com')
    await page.waitForTimeout(400)
    await page.screenshot({ path: `docs/screens/${STEP}/library-${theme}-${material}.png` })
    // The list itself: one compact row per item, by kind.
    await d.getByText('Icon sets', { exact: false }).last().scrollIntoViewIfNeeded()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/library-list-${theme}-${material}.png` })
  })
}

test('core skills: the three by default, one removed, another added (D-214)', async ({ page }) => {
  const d = await openLibrary(page, '', [])
  const core = d.locator('section').filter({ has: page.getByRole('heading', { name: 'Core skills' }) })
  for (const n of ['Impeccable', 'Taste', 'UI UX Pro Max'])
    await expect(core.getByText(n, { exact: true })).toBeVisible()
  await core.getByRole('button', { name: 'Remove Taste' }).click()
  await expect(core.getByText('Taste', { exact: true })).toHaveCount(0)
  await core.getByRole('button', { name: 'Add a core skill' }).click()
  await page.getByRole('menuitem', { name: 'Frontend design' }).click()
  await expect(core.getByText('Frontend design', { exact: true })).toBeVisible()
})
