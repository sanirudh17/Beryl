// SPDX-License-Identifier: AGPL-3.0-only
import { defineConfig } from '@playwright/test'

const devPort = Number(process.env.BERYL_DEV_PORT ?? 5180)
const baseURL = `http://localhost:${devPort}`

export default defineConfig({
  testDir: 'e2e',
  timeout: 30_000,
  fullyParallel: true,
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
