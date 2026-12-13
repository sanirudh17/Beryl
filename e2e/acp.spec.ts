// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 7: the access-mode menu, permission cards, and the title bar's sliding highlight between
 * home and a tab, against the browser preview (`?agents` fakes installed agents). Screens go to
 * docs/screens/07-acp/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '07-acp'
const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

async function shot(page: Page, name: string) {
  if (process.env.SCREENS) await page.screenshot({ path: `docs/screens/${STEP}/${name}` })
}

/** Puts a waiting permission card in the dock, as an ACP `session/request_permission` would. */
async function fakePermission(page: Page) {
  await page.evaluate(() => {
    const m = (
      window as unknown as {
        __beryl: { useAgentSession: { getState: () => unknown; setState: (s: object) => void } }
      }
    ).__beryl
    const st = m.useAgentSession.getState() as { activeId: string; threads: Record<string, object> }
    const thread = {
      ...st.threads[st.activeId],
      messages: [
        { id: 'u1', role: 'user', text: 'List the files in this project.', thought: '', tools: [], state: 'done' },
        {
          id: 'a1',
          turnId: 't1',
          role: 'assistant',
          agentId: 'claude',
          modelLabel: 'Opus 5.5',
          text: '',
          thought: '',
          statusLine: 'Waiting for you…',
          tools: [{ id: 'x', name: 'Bash', summary: 'List the project folder', state: 'running' }],
          state: 'running',
          permissions: [
            {
              requestId: 'r1',
              title: 'dir',
              toolKind: 'execute',
              options: [
                { id: 'once', name: 'Allow', kind: 'allow_once' },
                { id: 'no', name: 'Reject', kind: 'reject_once' },
              ],
            },
          ],
        },
      ],
      activeTurnId: 't1',
    }
    m.useAgentSession.setState({ threads: { ...st.threads, [st.activeId]: thread } })
  })
}

test('access modes: four rows that do not overlap, each with its own icon, and choosing one sticks', async ({
  page,
}) => {
  await page.goto('/?agents')
  await page.getByRole('button', { name: 'Connect AI' }).click()
  const trigger = page.getByRole('button', { name: /^Access:/ })
  await expect(trigger).toHaveAttribute('aria-label', 'Access: Auto-accept edits')
  await trigger.click()
  const rows = page.getByRole('menuitemradio')
  await expect(rows).toHaveCount(4)
  const boxes = await rows.evaluateAll((els) => els.map((e) => e.getBoundingClientRect()).map((r) => [r.top, r.bottom]))
  for (let i = 1; i < boxes.length; i++) expect(boxes[i]?.[0]).toBeGreaterThanOrEqual(boxes[i - 1]?.[1] ?? 0)
  const icons = await rows.evaluateAll((els) => els.map((e) => e.querySelector('svg')?.innerHTML ?? ''))
  expect(new Set(icons).size).toBe(4)
  await rows.filter({ hasText: 'Supervised' }).click()
  await expect(trigger).toHaveAttribute('aria-label', 'Access: Supervised')
})

test('access is per chat: Full access in one chat does not become the next chat’s mode', async ({ page }) => {
  await page.goto('/?agents')
  await page.getByRole('button', { name: 'Connect AI' }).click()
  await fakePermission(page)
  const trigger = page.getByRole('button', { name: /^Access:/ })
  await trigger.click()
  await page.getByRole('menuitemradio').filter({ hasText: 'Full access' }).click()
  await expect(trigger).toHaveAttribute('aria-label', 'Access: Full access')
  await page.getByRole('button', { name: 'New chat', exact: true }).click()
  await expect(trigger).toHaveAttribute('aria-label', 'Access: Auto-accept edits')
  // A reload starts fresh chats at the default too.
  await page.reload()
  if ((await page.getByRole('button', { name: 'Connect AI' }).getAttribute('aria-pressed')) !== 'true')
    await page.getByRole('button', { name: 'Connect AI' }).click()
  await expect(page.getByRole('button', { name: /^Access:/ })).toHaveAttribute(
    'aria-label',
    'Access: Auto-accept edits',
  )
})

test('a permission card offers Allow once, Always for this chat (unless Supervised) and Deny', async ({ page }) => {
  await page.goto('/?agents')
  await page.getByRole('button', { name: 'Connect AI' }).click()
  await fakePermission(page)
  const card = page.getByRole('alertdialog', { name: 'The agent asks for permission' })
  await expect(card).toContainText('Wants to run a command')
  await expect(card.getByRole('button')).toHaveText(['Allow once', 'Always for this chat', 'Deny'])
  await page.getByRole('button', { name: /^Access:/ }).click()
  await page.getByRole('menuitemradio').filter({ hasText: 'Supervised' }).click()
  await expect(card.getByRole('button')).toHaveText(['Allow once', 'Deny'])
})

test('the title bar highlight slides between home and a tab', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('tab').first()).toBeVisible()
  // Motion is off until the launch settles (D-209).
  await expect(page.locator('html')).not.toHaveAttribute('data-launching', { timeout: 6000 })
  const pillX = () => page.evaluate(() => document.querySelector('.tab-pill')?.getBoundingClientRect().x ?? Number.NaN)
  await page.getByRole('button', { name: 'All projects' }).first().click()
  await page.waitForTimeout(400)
  const homeX = await pillX()
  const homeButtonX = await page.locator('[data-tab="home"]').evaluate((e) => e.getBoundingClientRect().x)
  expect(Math.abs(homeX - homeButtonX)).toBeLessThan(2)
  await page.getByRole('tab').first().click()
  await page.waitForTimeout(60)
  const mid = await pillX()
  await page.waitForTimeout(500)
  const tabX = await pillX()
  expect(tabX).toBeGreaterThan(homeX)
  expect(mid).toBeGreaterThan(homeX)
  expect(mid).toBeLessThan(tabX)
})

test('screens: access menu and permission card in all four appearances', async ({ page }) => {
  test.skip(!process.env.SCREENS, 'screens only')
  for (const [theme, material] of COMBOS) {
    await page.goto(`/?agents&theme=${theme}&material=${material}`)
    // Connect AI toggles, and the dock stays open across these reloads.
    const connect = page.getByRole('button', { name: 'Connect AI' })
    if ((await connect.getAttribute('aria-pressed')) !== 'true') await connect.click()
    await fakePermission(page)
    await page.waitForTimeout(250)
    await shot(page, `permission-${theme}-${material}.png`)
    await page.getByRole('button', { name: /^Access:/ }).click()
    await page.waitForTimeout(250)
    await shot(page, `access-${theme}-${material}.png`)
  }
})
