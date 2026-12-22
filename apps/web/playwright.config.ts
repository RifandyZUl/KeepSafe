import { defineConfig } from '@playwright/test';

// Browser end-to-end tests. By default they run against an already-started
// stack (docker compose up) at http://localhost:8088 using the locally
// installed Microsoft Edge. Override with:
//   E2E_BASE_URL=http://localhost:4173 E2E_CHANNEL=chromium npx playwright test
const baseURL = process.env.E2E_BASE_URL ?? 'http://localhost:8088';
const channel = process.env.E2E_CHANNEL ?? 'msedge';

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 2 : undefined,
  reporter: [['list']],
  use: {
    baseURL,
    ...(channel === 'chromium' ? {} : { channel }),
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
});
