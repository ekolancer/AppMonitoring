import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './visual',
  snapshotPathTemplate: '{testDir}/baseline/{projectName}/{arg}{ext}',
  timeout: 120_000,
  workers: 3,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  updateSnapshots: 'none',
  expect: {
    timeout: 5000,
    // macOS ARM64 text antialiasing varied by up to 38 pixels across local and CI renders.
    toHaveScreenshot: { animations: 'disabled', caret: 'hide', threshold: 0.20, maxDiffPixels: 48 },
  },
  use: {
    baseURL: 'http://127.0.0.1:43227',
    locale: 'id-ID', timezoneId: 'Asia/Jakarta', reducedMotion: 'reduce',
    serviceWorkers: 'block', deviceScaleFactor: 1,
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'desktop', use: { viewport: { width: 1365, height: 768 } } },
    { name: 'tablet', use: { viewport: { width: 820, height: 1180 }, hasTouch: true, isMobile: true } },
    { name: 'mobile', use: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } },
  ],
  webServer: {
    command: 'npm run build && npm run preview -- --port 43227',
    url: 'http://127.0.0.1:43227',
    reuseExistingServer: false,
  },
});
