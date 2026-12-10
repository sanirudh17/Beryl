// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Screens for the Cape study (D-193 onwards) in all four appearances, written to
 * docs/screens/16-cape/ when SCREENS=1.
 */

import { expect, test } from '@playwright/test'

const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

test.skip(!process.env.SCREENS, 'screens only on request')

for (const [theme, material] of COMBOS) {
  test(`bottom tools, busy tab and minimized dock: ${theme} ${material}`, async ({ page }) => {
    await page.goto(`/?agents&theme=${theme}&material=${material}`)
    await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
    // An agent at work in this project: the tab shows the working mark.
    await page.evaluate(() => {
      const w = window as unknown as {
        __beryl: {
          useDoc: { getState: () => { project: { id: string } | null } }
          useAgentSession: { setState: (f: (s: { threads: Record<string, object> }) => object) => void }
        }
      }
      const pid = w.__beryl.useDoc.getState().project?.id
      w.__beryl.useAgentSession.setState((s) => ({
        threads: {
          ...s.threads,
          demo: { id: 'demo', title: 'Tighten the hero', projectId: pid, activeTurnId: 't', messages: [] },
        },
      }))
    })
    // Show the minimap as it shows while panning.
    await page.getByLabel(/^Minimap/).hover()
    await page.waitForTimeout(400)
    await page.screenshot({ path: `docs/screens/16-cape/tools-${theme}-${material}.png` })
    // The floating dock, minimized to its pill.
    await page.evaluate(() => {
      type S = { panels: { dock: object } }
      const w = window as unknown as {
        __beryl: { useSettings: { getState: () => { update: (f: (x: S) => S) => void } } }
      }
      w.__beryl.useSettings.getState().update((x) => ({
        ...x,
        panels: {
          ...x.panels,
          dock: { ...x.panels.dock, mode: 'floating', open: true, minimized: true, x: 420, y: 260 },
        },
      }))
    })
    await expect(page.getByRole('button', { name: /^Agent, minimized/ })).toBeVisible()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/16-cape/dock-minimized-${theme}-${material}.png` })
  })
}
