// SPDX-License-Identifier: AGPL-3.0-only
import { defineConfig } from '@playwright/test'

const devPort = Number(process.env.BERYL_DEV_PORT ?? 5180)
const baseURL = `http://localhost:${devPort}`

export default defineConfig({
  testDir: 'e2e',
  timeout: 30_000,
  fullyParallel: true,
  // On GitHub's shared runners a test can lose a race with the machine (a dev server that briefly
  // refuses a connection under load); a retry tells that apart from a real failure, which fails
  // every try and is still reported (D-238).
  retries: process.env.CI ? 2 : 0,
  reporter: [['list']],
  use: {
    baseURL,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
  },
  webServer: {
    command: 'pnpm dev',
    url: baseURL,
    reuseExistingServer: true,
    timeout: 60_000,
  },
})
