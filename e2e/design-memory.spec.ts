// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 10: design memory (D-157): the brief, rules the user approves, pinned references and
 * decisions in the Brief tab, and what of it reaches every agent turn. Screens go to
 * docs/screens/10-design-system/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '10-design-system'

type Rule = { id: string; text: string; status: string }
type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        project: { id: string } | null
        nodes: Map<string, { id: string; name?: string | null; kind: string }>
      }
    }
    useSel: { getState: () => { set: (ids: string[]) => void } }
    useUi: { getState: () => { setLeftTab: (t: string) => void } }
    useMemory: {
      getState: () => {
        load: (p: string) => Promise<unknown>
        byProject: Record<
          string,
          {
            briefLine: string | null
            rules: Rule[]
            pins: unknown[]
            decisions: { what: string; why: string | null }[]
          }
        >
      }
    }
    memoryApi: {
      setBrief: (p: string, t: string) => Promise<unknown>
      previewPropose: (p: string, r: object) => Rule
      decide: (p: string, what: string, why: string | null) => Promise<unknown>
      putGuide: (p: string, g: object) => Promise<unknown>
    }
    designLines: (p: string) => string[]
  }
}

const BRIEF = `# Brief

## Goals

- Tell surfers in one glance whether the morning session is worth it

## Audience

Local surfers checking before dawn, one-handed, half awake.

## Assumptions

- Tide, swell and wind matter more than temperature

## Decisions

- Dark first; the app opens at 5 a.m.

## Open questions

- Do we show more than one spot?
`

async function open(page: Page, query = '') {
  await page.goto(`/?${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
  return page.evaluate(() => (window as unknown as W).__beryl.useDoc.getState().project?.id ?? '')
}

const memoryOf = (page: Page, project: string) =>
  page.evaluate((p) => (window as unknown as W).__beryl.useMemory.getState().byProject[p], project)

const frameId = (page: Page) =>
  page.evaluate(() => {
    for (const n of (window as unknown as W).__beryl.useDoc.getState().nodes.values())
      if (n.kind === 'frame' && n.name === 'Home — Desktop') return n.id
    return ''
  })

test('the brief, written in its tab, gives every turn its first goal (D-157)', async ({ page }) => {
  const project = await open(page)
  await page.getByRole('tab', { name: 'Brief' }).click()
  await page.getByRole('button', { name: 'Start a brief' }).click()
  const editor = page.getByRole('textbox', { name: 'Project brief' })
  await expect(editor).toHaveValue(/## Goals/)
  await editor.fill(BRIEF)
  await editor.blur()
  await expect
    .poll(async () => (await memoryOf(page, project))?.briefLine)
    .toBe('Tell surfers in one glance whether the morning session is worth it')
  const lines = await page.evaluate((p) => (window as unknown as W).__beryl.designLines(p), project)
  expect(lines[0]).toBe(
    'Brief: Tell surfers in one glance whether the morning session is worth it (get_brief for the whole brief)',
  )
  expect(lines.some((l) => l.startsWith('Design system:'))).toBe(true)
})

test('rules: the user writes one, approves a proposal, dismisses another; only approved rules reach agents', async ({
  page,
}) => {
  const project = await open(page)
  await page.getByRole('tab', { name: 'Brief' }).click()
  const add = page.getByRole('textbox', { name: 'Add a rule' })
  await add.fill('Never pure black text')
  await add.press('Enter')
  await expect(page.locator('[data-rules] ol li')).toHaveCount(1)

  await page.evaluate(async (p) => {
    const w = (window as unknown as W).__beryl
    w.memoryApi.previewPropose(p, {
      text: 'Cards use a 14px radius.',
      why: 'You said this 3 times.',
      source: 'distiller',
      evidence: ['make the card corners 14', 'cards should be 14px round', 'radius 14 on cards please'],
      count: 3,
    })
    w.memoryApi.previewPropose(p, {
      text: 'Use emoji in headings.',
      why: null,
      source: 'agent:codex',
      evidence: [],
      count: 1,
    })
    await w.useMemory.getState().load(p)
  }, project)
  const first = page.locator('[data-proposal]').first()
  await expect(first).toContainText('You said this 3 times.')
  await first.getByRole('button', { name: 'Why' }).click()
  await expect(first).toContainText('cards should be 14px round')
  // Reworded before approving.
  await first.getByRole('textbox', { name: 'Proposed rule' }).fill('Cards use a 14px corner radius.')
  await first.getByRole('button', { name: 'Approve' }).click()
  const second = page.locator('[data-proposal]').first()
  await expect(second).toContainText('Proposed by codex')
  await second.getByRole('button', { name: 'Dismiss' }).click()
  await expect(page.locator('[data-proposal]')).toHaveCount(0)
  await expect(page.locator('[data-rules] ol li')).toHaveCount(2)

  const lines = await page.evaluate((p) => (window as unknown as W).__beryl.designLines(p), project)
  const rules = lines.find((l) => l.startsWith('Rules'))
  expect(rules).toContain('1) Never pure black text')
  expect(rules).toContain('2) Cards use a 14px corner radius.')
  expect(rules).not.toContain('emoji')
})

test('a frame pinned as a reference and a decision with its reason', async ({ page }) => {
  const project = await open(page)
  const id = await frameId(page)
  await page.evaluate((i) => (window as unknown as W).__beryl.useSel.getState().set([i]), id)
  await page.getByRole('button', { name: 'Pin as reference' }).click()
  await expect(page.getByRole('button', { name: 'Pinned' })).toHaveAttribute('aria-pressed', 'true')
  await page.evaluate(() => (window as unknown as W).__beryl.useSel.getState().set([]))
  await page.getByRole('tab', { name: 'Brief' }).click()
  await expect(page.getByRole('button', { name: 'Home — Desktop', exact: true })).toBeVisible()
  const lines = await page.evaluate((p) => (window as unknown as W).__beryl.designLines(p), project)
  expect(lines.find((l) => l.startsWith('Pinned references'))).toContain(`Home — Desktop (#${id})`)

  const decide = page.getByRole('textbox', { name: 'Record a decision' })
  await decide.fill('Serif headings because the brand is editorial')
  await decide.press('Enter')
  await expect
    .poll(async () => (await memoryOf(page, project))?.decisions[0])
    .toEqual(expect.objectContaining({ what: 'Serif headings', why: 'the brand is editorial' }))
  await page.getByRole('button', { name: 'Unpin Home — Desktop' }).click({ force: true })
  await expect.poll(async () => (await memoryOf(page, project))?.pins.length).toBe(0)
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`design memory screens: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS, 'screens only')
    const project = await open(page, `theme=${theme}&material=${material}`)
    const id = await frameId(page)
    await page.evaluate(
      async ({ p, brief, frame }) => {
        const w = (window as unknown as W).__beryl
        await w.memoryApi.setBrief(p, brief)
        await w.memoryApi.decide(p, 'Dark first', 'the app opens at 5 a.m.')
        await w.memoryApi.decide(p, 'One spot per screen', 'glanceable before the first coffee')
        await w.memoryApi.putGuide(p, { id: '', name: 'Brand voice', text: 'Short. Local. No hype.', active: true })
        await w.memoryApi.putGuide(p, { id: '', name: 'Accessibility', text: 'AA contrast at night.', active: false })
        w.memoryApi.previewPropose(p, {
          text: 'Cards use a 14px corner radius.',
          why: 'You said this 3 times.',
          source: 'distiller',
          evidence: [],
          count: 3,
        })
        const { addRule } = w.memoryApi as unknown as { addRule: (p: string, t: string) => Promise<unknown> }
        await addRule(p, 'Never pure black text; ink is #0f1d2b')
        await addRule(p, 'Numbers use tabular figures')
        const pin = (w.memoryApi as unknown as { pin: (p: string, x: object) => Promise<unknown> }).pin
        await pin(p, { page: 'x', frame, name: 'Home — Desktop', note: null })
        await w.useMemory.getState().load(p)
      },
      { p: project, brief: BRIEF, frame: id },
    )
    await page.getByRole('tab', { name: 'Brief' }).click()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/memory-${theme}-${material}.png` })
  })
}
