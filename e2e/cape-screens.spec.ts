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

for (const [theme, material] of COMBOS) {
  test(`home with folders: ${theme} ${material}`, async ({ page }) => {
    await page.goto(`/?theme=${theme}&material=${material}`)
    await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
    await page.waitForTimeout(600)
    // The sample page's two frames, as the cards' pictures (the preview's new projects are empty
    // and the preview takes no thumbnails).
    const shot = async (clip: { x: number; y: number; width: number; height: number }) =>
      `data:image/png;base64,${(await page.screenshot({ clip })).toString('base64')}`
    const thumbs = [
      await shot({ x: 302, y: 264, width: 600, height: 338 }),
      await shot({ x: 939, y: 264, width: 183, height: 396 }),
    ]
    const home = page.getByRole('button', { name: 'All projects' })
    for (let i = 0; i < 5; i++) {
      await home.click()
      await page.getByRole('button', { name: 'New project' }).click()
      await expect(page.getByRole('tablist', { name: 'Open files' })).toBeVisible()
    }
    await home.click()
    await page.evaluate(async (thumbs) => {
      type R = { path: string; name: string; thumb: string | null; folder: string | null }
      type W = {
        getState: () => {
          recent: R[]
          createFolder: (paths?: string[]) => Promise<{ id: string } | null>
          renameFolder: (id: string, name: string) => Promise<void>
        }
        setState: (p: object) => void
      }
      const w = (window as unknown as { __beryl: { useWorkspace: W } }).__beryl.useWorkspace
      const paths = [...w.getState().recent].sort((a, b) => a.name.localeCompare(b.name)).map((r) => r.path)
      const a = await w.getState().createFolder(paths.slice(0, 3))
      if (a) await w.getState().renameFolder(a.id, 'Harbor launch')
      const b = await w.getState().createFolder(paths.slice(3, 4))
      if (b) await w.getState().renameFolder(b.id, 'Archive')
      const names = ['Hero studies', 'Tide app', 'Pricing page', 'Onboarding', 'Brand marks', 'Harbor']
      w.setState({
        recent: w.getState().recent.map((r) => {
          const i = paths.indexOf(r.path)
          return { ...r, name: names[i] ?? r.name, thumb: thumbs[i % 2] }
        }),
      })
    }, thumbs)
    await expect(page.getByRole('button', { name: /^Open folder Harbor launch,/ })).toBeVisible()
    await page.mouse.move(5, 5)
    await page.waitForTimeout(500)
    await page.screenshot({ path: `docs/screens/16-cape/folders-${theme}-${material}.png` })
    // Hover: the sheets fan.
    await page.getByRole('button', { name: /^Open folder Harbor launch,/ }).hover()
    await page.waitForTimeout(400)
    await page.screenshot({ path: `docs/screens/16-cape/folders-hover-${theme}-${material}.png` })
    // Dragging a project over a folder: its front tips open, and the label says what a drop does.
    const from = await page.getByRole('button', { name: 'Open Brand marks', exact: true }).boundingBox()
    const to = await page.getByRole('button', { name: /^Open folder Archive,/ }).boundingBox()
    if (!from || !to) throw new Error('cards not visible')
    await page.mouse.move(from.x + from.width / 2, from.y + 60)
    await page.mouse.down()
    for (let i = 1; i <= 10; i++)
      await page.mouse.move(
        from.x + from.width / 2 + ((to.x + to.width / 2 - from.x - from.width / 2) * i) / 10,
        from.y + 60 + ((to.y + 90 - from.y - 60) * i) / 10,
      )
    await page.waitForTimeout(350)
    await page.screenshot({ path: `docs/screens/16-cape/folders-drop-${theme}-${material}.png` })
    await page.keyboard.press('Escape')
    await page.mouse.up()
    // A card's menu: notes sit under their labels, inside the popup.
    await page.getByRole('button', { name: 'Open Harbor', exact: true }).click({ button: 'right' })
    await page.waitForTimeout(250)
    await page.screenshot({ path: `docs/screens/16-cape/folders-menu-${theme}-${material}.png` })
    await page.keyboard.press('Escape')
  })
}

// Shader layers (D-197): a hero on a liquid-warp ground, and the Custom GLSL editor naming a
// broken line.
const CUSTOM = `void main() {
  vec2 p = (uv - 0.5) * vec2(res.x / res.y, 1.0);
  float r = length(p) + 0.06 * sin(t * 0.8 + p.x * 6.0);
  vec3 col = mix(c1, c0, smoothstep(0.0, 0.75, r));
  o = vec4(mix(col, c2, smoothstep(0.55, 0.95, r) * 0.5), 1.0);
}`
for (const [theme, material] of COMBOS) {
  test(`shader layers and the GLSL editor: ${theme} ${material}`, async ({ page }) => {
    await page.goto(`/?theme=${theme}&material=${material}`)
    await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
    await page.waitForTimeout(400)
    await page.evaluate(async (glsl) => {
      type N = { id: string; kind: string; name?: string | null }
      const w = window as unknown as {
        __beryl: {
          useDoc: { getState: () => { nodes: Map<string, N>; ops: (f: string, ops: unknown[]) => Promise<unknown> } }
          useSel: { getState: () => { set: (ids: string[]) => void } }
        }
      }
      const doc = w.__beryl.useDoc.getState()
      const f = [...doc.nodes.values()].find((n) => n.kind === 'frame' && n.name === 'Home — Desktop')?.id ?? ''
      await doc.ops(f, [
        {
          op: 'insert_html',
          parent: f,
          position: 'first',
          html: `<section data-b-name="Shader hero" style="position: relative; height: 560px; display: flex; flex-direction: column; justify-content: flex-end; gap: 14px; padding: 64px; box-sizing: border-box"><h1 style="margin: 0px; font-family: Geist; font-size: 72px; line-height: 1; letter-spacing: -0.03em; color: #ffffff; max-width: 12ch">Models that read the room</h1><p style="margin: 0px; font-family: Geist; font-size: 18px; color: rgba(255,255,255,0.72)">Shader grounds play on the web and hold still in pictures.</p></section>`,
        },
      ])
      const nodes = [...w.__beryl.useDoc.getState().nodes.values()]
      const hero = nodes.find((n) => n.name === 'Shader hero')?.id ?? ''
      await w.__beryl.useDoc.getState().ops(f, [
        {
          op: 'set_material',
          ids: [hero],
          material: {
            kind: 'shader',
            shader: 'custom',
            glsl,
            colors: '#0b1020, #6d5dfc, #22d3ee',
            speed: '20',
            contrast: 'on',
          },
        },
      ])
      w.__beryl.useSel.getState().set([hero])
    }, CUSTOM)
    const panel = page.locator('[data-material-section]')
    await panel.scrollIntoViewIfNeeded()
    await page.waitForTimeout(900)
    await page.screenshot({ path: `docs/screens/16-cape/shader-custom-${theme}-${material}.png` })
    const box = panel.getByRole('textbox', { name: 'GLSL' })
    await box.fill(CUSTOM.replace('1.0);\n}', '1.0)\n}'))
    await box.press('Control+Enter')
    await expect(panel.getByRole('alert')).toBeVisible()
    await page.screenshot({ path: `docs/screens/16-cape/shader-error-${theme}-${material}.png` })
  })
}
