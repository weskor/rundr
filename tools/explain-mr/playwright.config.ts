import { defineConfig } from '@playwright/test';

// Electron e2e through `_electron`. Always one worker: each test owns a real window.
// `npm run e2e` wraps this in `xvfb-run -a` on Linux so nothing appears on the desktop.
export default defineConfig({
  testDir: 'tests/e2e',
  outputDir: 'test-results',
  workers: 1,
  fullyParallel: false,
  forbidOnly: true,
  retries: 0,
  timeout: 60_000,
  expect: { timeout: 5_000 },
  reporter: [['list']],
  use: { trace: 'retain-on-failure' },
});
