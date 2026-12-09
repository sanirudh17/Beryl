// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Windows display scaling (BUILD §14 step 15): a 1920×1080 screen at 100, 125, 150 and 200% gives
 * these CSS viewports at these device pixel ratios. The shell must fit without scrolling or
 * clipping its controls. Screenshots go to docs/screens/15-release/ when SCREENS=1.
 */
import { expect, test } from '@playwright/test'

const SCALES = [
  { pct: 100, dpr: 1, w: 1920, h: 1040 },
  { pct: 125, dpr: 1.25, w: 1536, h: 832 },
  { pct: 150, dpr: 1.5, w: 1280, h: 693 },
  // The window's minimum size (960×600) is larger than a 1080p screen at 200%, so Windows
  // shows it at its minimum.
  { pct: 200, dpr: 2, w: 960, h: 600 },
]

for (const s of SCALES) {
  test.describe(`${s.pct}% scaling`, () => {
    test.use({ viewport: { width: s.w, height: s.h }, deviceScaleFactor: s.dpr })
    test(`the shell fits at ${s.pct}%`, async ({ page }) => {
      await page.goto('/?theme=light&material=solid')
      await expect(page.getByRole('button', { name: 'Connect AI' })).toBeVisible()
      const overflow = await page.evaluate(() => ({
        x: document.documentElement.scrollWidth - window.innerWidth,
        y: document.documentElement.scrollHeight - window.innerHeight,
      }))
      expect(overflow.x).toBeLessThanOrEqual(0)
      expect(overflow.y).toBeLessThanOrEqual(0)
      // Every button is inside the window, or inside a panel that scrolls to it; the panels
      // themselves fit.
      const outside = await page.evaluate(() => {
        const scroller = (el: Element) => {
          for (let p = el.parentElement; p; p = p.parentElement) {
            const o = getComputedStyle(p).overflowY
            if ((o === 'auto' || o === 'scroll') && p.scrollHeight > p.clientHeight) return p
          }
          return null
        }
        const out = (r: DOMRect) => r.right > window.innerWidth + 0.5 || r.bottom > window.innerHeight + 0.5
        return [...document.querySelectorAll('button')]
          .filter((b) => b.offsetParent !== null && b.getBoundingClientRect().width > 0)
          .filter((b) => {
            const s = scroller(b)
            return s ? out(s.getBoundingClientRect()) : out(b.getBoundingClientRect())
          })
          .map((b) => b.getAttribute('aria-label') || b.textContent?.trim())
      })
      expect(outside).toEqual([])
      if (process.env.SCREENS) {
        await page.waitForTimeout(450)
        await page.screenshot({ path: `docs/screens/15-release/scale-${s.pct}.png` })
      }
    })
  })
}
