// SPDX-License-Identifier: AGPL-3.0-only
import { expect, it, vi } from 'vitest'
import { type DesignSystem, designApi, useDesign } from './system'

it('a slow first load never replaces a newer one', async () => {
  const answers: ((s: DesignSystem) => void)[] = []
  vi.spyOn(designApi, 'system').mockImplementation(() => new Promise((r) => answers.push(r)))
  const sys = (css: string) => ({ css }) as DesignSystem
  const first = useDesign.getState().load('p')
  const second = useDesign.getState().load('p')
  answers[1]?.(sys('new'))
  await second
  answers[0]?.(sys('old'))
  await first
  expect(useDesign.getState().byProject.p?.css).toBe('new')
})
