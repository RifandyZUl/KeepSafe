import { defineConfig } from '@playwright/test';

// Browser end-to-end tests. By default they run against an already-started
// stack (docker compose up) at http://localhost:8088 using the locally
// installed Microsoft Edge plus Playwright's Firefox and WebKit
// (`npx playwright install firefox webkit`; pick one with `--project=webkit`).
// The authenticated journey reads mail from the API container
// (E2E_API_CONTAINER, default keepsafe-api-1). Override with:
//   E2E_BASE_URL=http://localhost:4173 E2E_CHANNEL=chromium npx playwright test
const baseURL = process.env.E2E_BASE_URL ?? 'http://localhost:8088';
const channel = process.env.E2E_CHANNEL ?? 'msedge';

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  workers: 2,
  reporter: [['list']],
  use: {
    baseURL,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: channel, use: channel === 'chromium' ? {} : { channel } },
    { name: 'firefox', use: { browserName: 'firefox' } },
    { name: 'webkit', use: { browserName: 'webkit' } },
  ],
});
