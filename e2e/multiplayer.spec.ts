// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 9b: Multiplayer rooms, sharing UI, presence cursors & selections, per-frame editing pills,
 * owner-labelled remote agents, follow mode, and shared task-board controls.
 * Captures all four appearances to docs/screens/09-multiplayer/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '09-multiplayer'
const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

async function shot(page: Page, name: string) {
  if (process.env.SCREENS) await page.screenshot({ path: `docs/screens/${STEP}/${name}` })
}

type W = {
  __beryl: {
    useDoc: {
      getState: () => { project: { id: string } | null; pageId: string; nodes: Map<string, { name?: string }> }
    }
    useCollab: {
      getState: () => {
        rooms: Record<string, { roomId: string; epoch: number; peers: { peerId: string }[] }>
        followPeerId: string | null
        hostRoom: (
          project: string,
          opts: { displayName?: string; defaultRole: string; allowSaveCopy: boolean; relayUrl?: string },
        ) => Promise<unknown>
        simulatePeerJoin: (project: string, peer: object, awareness?: object) => void
        simulateLanRooms: (list: object[]) => void
      }
      setState: (s: object) => void
    }
    useUi: {
      getState: () => { zoom: number; panX: number; panY: number; setView: (v: object) => void }
    }
    useRunner: { getState: () => { paused: string[]; togglePaused: (p: string) => void } }
    board: { put: (project: string, t: object) => Promise<unknown> }
    refreshBoard: (project: string) => Promise<void>
  }
}

async function open(page: Page, query = '') {
  await page.goto(`/?agents${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}

/** Starts a preview room with two remote peers, live cursors, selections, and a remote owner-labelled agent. */
async function seedRoom(page: Page) {
  await page.evaluate(async () => {
    const w = window as unknown as W
    const doc = w.__beryl.useDoc.getState()
    const project = doc.project?.id ?? ''
    const pageId = doc.pageId
    const hero = [...doc.nodes.entries()].find(([, n]) => n.name === 'Hero')?.[0] ?? ''
    const frame = [...doc.nodes.entries()].find(([, n]) => n.name === 'Home — Desktop')?.[0] ?? ''
    await w.__beryl.useCollab.getState().hostRoom(project, {
      displayName: 'Anirudh',
      defaultRole: 'edit',
      allowSaveCopy: true,
    })
    w.__beryl.useCollab.getState().simulatePeerJoin(
      project,
      { peerId: 'peer-alice', name: 'Alice Chen', colour: '#ae3ec9', role: 'edit', online: true },
      {
        page: pageId,
        cursor: { x: 420, y: 240 },
        selection: hero ? [hero] : [],
        viewport: { panX: 280, panY: 130, zoom: 0.42 },
        agents: [
          {
            client: 'claude-9f2a10',
            agentId: 'claude',
            label: 'Claude Code',
            ownerName: 'Alice Chen',
            colour: '#e8590c',
            page: pageId,
            focus: frame ? [frame] : [],
            status: 'Refining hero spacing',
          },
        ],
      },
    )
    w.__beryl.useCollab.getState().simulatePeerJoin(
      project,
      { peerId: 'peer-bob', name: 'Bob', colour: '#1098ad', role: 'comment', online: true },
      {
        page: pageId,
        cursor: { x: 980, y: 520 },
        selection: [],
        viewport: { panX: 160, panY: 90, zoom: 0.5 },
        agents: [],
      },
    )
  })
}

test('Share popover hosts an E2E room, switches link roles, changes peer role, and rotates key on revoke', async ({
  page,
}) => {
  await open(page)
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Share' })
  await expect(dialog).toContainText('Share this file')
  await dialog.getByRole('textbox', { name: 'Your name' }).fill('Anirudh')
  await dialog.getByRole('button', { name: 'Start room' }).click()

  await expect(dialog).toContainText('Room live')
  await expect(dialog.locator('[data-room-epoch="0"]')).toBeVisible()
  const inviteEl = dialog.locator('[data-invite-url]')
  const editUrl = (await inviteEl.textContent()) ?? ''
  expect(editUrl).toContain('beryl://room/')
  expect(editUrl).toContain('role=edit')
  expect(editUrl).toContain('#key=')

  // Switching invite access updates the link role immediately.
  await dialog.getByRole('radiogroup', { name: 'Invite link access' }).getByRole('radio', { name: 'View' }).click()
  await expect(inviteEl).toContainText('role=view')

  // Simulate Alice joining, verify peer list, change her role, then revoke her (epoch bumps 0 -> 1).
  await page.evaluate(() => {
    const w = window as unknown as W
    const project = w.__beryl.useDoc.getState().project?.id ?? ''
    w.__beryl.useCollab.getState().simulatePeerJoin(project, {
      peerId: 'peer-alice',
      name: 'Alice Chen',
      colour: '#ae3ec9',
      role: 'edit',
      online: true,
    })
  })
  const aliceRow = dialog.locator('[data-peer-row="peer-alice"]')
  await expect(aliceRow).toContainText('Alice Chen')

  await aliceRow.getByRole('button', { name: 'Change role for Alice Chen' }).click()
  await page.getByRole('menuitem', { name: 'Can comment' }).click()
  await expect(aliceRow).toContainText('Comment')

  await aliceRow.getByRole('button', { name: 'Revoke Alice Chen' }).click()
  await expect(aliceRow).toHaveCount(0)
  await expect(dialog.locator('[data-room-epoch="1"]')).toBeVisible()
  const rotatedUrl = (await inviteEl.textContent()) ?? ''
  expect(rotatedUrl).not.toBe(editUrl)

  await dialog.getByRole('button', { name: 'End room' }).click()
  await expect(dialog).toContainText('Start room')
})

test('Default link access carries into the live room, and the people list keeps one role column (D-155)', async ({
  page,
}) => {
  await open(page)
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Share' })
  await dialog.getByRole('radiogroup', { name: 'Default link access' }).getByRole('radio', { name: 'View' }).click()
  await dialog.getByRole('button', { name: 'Start room' }).click()
  await expect(dialog).toContainText('Room live')
  await expect(dialog.locator('[data-invite-url]')).toContainText('role=view')
  await expect(
    dialog.getByRole('radiogroup', { name: 'Invite link access' }).getByRole('radio', { name: 'View' }),
  ).toBeChecked()
  await expect(dialog.locator('[data-room-epoch="0"]')).toContainText('Encrypted')

  await page.evaluate(() => {
    const w = window as unknown as W
    const project = w.__beryl.useDoc.getState().project?.id ?? ''
    w.__beryl.useCollab
      .getState()
      .simulatePeerJoin(project, { peerId: 'peer-bob', name: 'Bob', colour: '#1098ad', role: 'comment', online: true })
  })
  const rows = dialog.locator('[data-peer-row]')
  await expect(rows).toHaveCount(2)
  // Every row is the same height, and the host's role label sits in the role-menu column.
  const boxes = await rows.evaluateAll((els) =>
    els.map((el) => {
      const r = el.getBoundingClientRect()
      const role = [...el.querySelectorAll('span,button')].find((n) =>
        /^(Host|View|Comment|Edit)$/.test((n.textContent ?? '').trim()),
      )
      const rr = role?.getBoundingClientRect()
      return { h: Math.round(r.height), roleRight: Math.round(rr?.right ?? -1) }
    }),
  )
  expect(new Set(boxes.map((b) => b.h)).size).toBe(1)
  // Role labels and role menus end on the same line (the menu's chevron sits past its text).
  const rights = boxes.map((b) => b.roleRight)
  expect(Math.max(...rights) - Math.min(...rights)).toBeLessThanOrEqual(20)
})

test('Presence shows peer cursors, selections, per-frame editors, owner-labelled agents, and Follow mode', async ({
  page,
}) => {
  await open(page)
  await seedRoom(page)

  // Title-bar avatar stack appears for peers in the room.
  const avatars = page.locator('[data-room-avatars]')
  await expect(avatars).toBeVisible()
  const aliceAvatar = avatars.locator('[data-peer-avatar="peer-alice"]')
  // A person icon in their colour (user report, 2026-12-08), not initials.
  await expect(aliceAvatar.locator('svg')).toHaveCount(1)
  await expect(aliceAvatar).toHaveText('')

  // Remote peer cursors, remote selection outline, per-frame editors pill, and owner-labelled remote agent.
  await expect(page.locator('[data-peer-cursor="peer-alice"]')).toContainText('Alice Chen')
  await expect(page.locator('[data-peer-cursor="peer-bob"]')).toContainText('Bob')
  await expect(page.locator('[data-peer-selection]').first()).toBeVisible()
  await expect(page.locator('[data-frame-editors]').first()).toContainText('Alice Chen')
  const remoteAgent = page.locator('[data-remote-agent-cursor="peer-alice:claude-9f2a10"]')
  await expect(remoteAgent).toContainText('Claude Code · Alice Chen')
  await expect(remoteAgent).toContainText('Refining hero spacing')
  // The owner is named once in the frame's pill, and every name pill reads at AA contrast (D-155).
  await expect(page.locator('[data-frame-editors]').first()).toHaveText(/Alice Chen, Claude Code$/)
  const ratios = await page
    .locator('[data-peer-cursor] span, [data-remote-agent-cursor] span:first-of-type, [data-peer-avatar] > span')
    .evaluateAll((els) => {
      const lum = (c: string) => {
        const [r, g, b] = (c.match(/\d+(\.\d+)?/g) ?? []).slice(0, 3).map((v) => {
          const x = Number(v) / 255
          return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4
        }) as [number, number, number]
        return 0.2126 * r + 0.7152 * g + 0.0722 * b
      }
      return els
        .map((el) => getComputedStyle(el))
        .filter((s) => s.backgroundColor && !s.backgroundColor.endsWith(', 0)') && s.backgroundColor !== 'transparent')
        .map((s) => {
          const a = lum(s.color)
          const b = lum(s.backgroundColor)
          return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
        })
    })
  expect(ratios.length).toBeGreaterThan(3)
  for (const r of ratios) expect(r).toBeGreaterThanOrEqual(4.5)

  // Click Alice's avatar to enter Follow mode: viewport snaps to Alice's camera.
  await aliceAvatar.click()
  await expect(page.locator('[data-following-peer="peer-alice"]')).toContainText('Following Alice Chen')
  const view = await page.evaluate(() => {
    const u = (window as unknown as W).__beryl.useUi.getState()
    return { panX: u.panX, panY: u.panY, zoom: u.zoom }
  })
  expect(view).toEqual({ panX: 280, panY: 130, zoom: 0.42 })

  // Stop following via pill close button.
  await page.getByRole('button', { name: 'Stop following' }).click()
  await expect(page.locator('[data-following-peer]')).toHaveCount(0)
})

test('Join tab lists LAN rooms, guest View-only role gates edits, and shared Task board shows peer owners', async ({
  page,
}) => {
  await open(page)
  await page.evaluate(() => {
    const w = window as unknown as W
    w.__beryl.useCollab.getState().simulateLanRooms([
      {
        roomId: 'rm-lan1',
        projectName: 'Design System',
        hostName: 'Maya',
        addr: '192.168.1.44:43120',
      },
    ])
  })

  await page.getByRole('button', { name: 'Share', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Share' })
  await dialog.getByRole('radiogroup', { name: 'Share or join' }).getByRole('radio', { name: 'Join' }).click()
  await expect(dialog).toContainText('Design System')
  await expect(dialog).toContainText('Hosted by Maya')

  // Join as a View-only guest with a valid link.
  await dialog
    .getByRole('textbox', { name: 'Invite link' })
    .fill('beryl://room/rm-lan1?role=view&lan=192.168.1.44:43120#key=0123456789abcdef0123456789abcdef')
  await dialog.getByRole('button', { name: 'Join room' }).click()
  await expect(dialog).toContainText('Connected · View only')
  await expect(page.locator('[data-room-role="view"]')).toContainText('View only')

  // Task board refuses queueing while View-only.
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /^Task board/ }).click()
  const boardPanel = page.getByRole('dialog', { name: 'Task board' })
  await expect(boardPanel).toContainText('View-only access')

  // Switch to a hosted room and verify shared-card toggle + owner display.
  await page.keyboard.press('Escape')
  await seedRoom(page)
  await page.evaluate(async () => {
    const w = window as unknown as W
    const doc = w.__beryl.useDoc.getState()
    const project = doc.project?.id ?? ''
    const runner = w.__beryl.useRunner.getState()
    if (!runner.paused.includes(project)) runner.togglePaused(project)
    await w.__beryl.board.put(project, {
      id: 'k-shared',
      title: 'Footer links',
      brief: '',
      status: 'queued',
      page: doc.pageId,
      agent: null,
      role: 'Designer',
      group: null,
      assignee: null,
      owner: 'Alice Chen',
      slot: null,
      result: [],
      note: null,
      attempts: 0,
      created: 1,
      updated: 1,
    })
    await w.__beryl.refreshBoard(project)
  })
  await page.getByRole('button', { name: /^Task board/ }).click()
  await expect(boardPanel.getByRole('switch', { name: 'Run cards queued by peers' })).toHaveAttribute(
    'aria-checked',
    'true',
  )
  await expect(boardPanel).toContainText('by Alice Chen')
})

test('screens: multiplayer canvas presence and Share popover in all four appearances', async ({ page }) => {
  test.skip(!process.env.SCREENS, 'screens only')
  for (const [theme, material] of COMBOS) {
    await open(page, `&theme=${theme}&material=${material}`)
    await seedRoom(page)
    const view = material === 'glass' ? { zoom: 0.28, panX: 90, panY: 130 } : { zoom: 0.28, panX: 340, panY: 130 }
    await page.evaluate((v) => {
      const w = window as unknown as W
      w.__beryl.useUi.getState().setView(v)
    }, view)
    await page.locator('[data-peer-avatar="peer-alice"]').click()
    await page.evaluate((v) => {
      const w = window as unknown as W
      w.__beryl.useUi.getState().setView(v)
    }, view)
    await page.waitForTimeout(350)
    await shot(page, `canvas-${theme}-${material}.png`)

    await page.getByRole('button', { name: 'Share', exact: true }).click()
    await page.evaluate((v) => {
      const w = window as unknown as W
      w.__beryl.useUi.getState().setView(v)
    }, view)
    await page.waitForTimeout(250)
    await shot(page, `share-${theme}-${material}.png`)
    await page.keyboard.press('Escape')
  }
})
