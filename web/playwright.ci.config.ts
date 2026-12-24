import { defineConfig } from '@playwright/test';
import config, { CHROMIUM, REAL_TIME } from './playwright.config';

/**
 * What CI runs before it publishes the page: in one browser, everything that needs no real time and
 * a few journeys that do. `npm run e2e` runs the rest, before a push.
 */
export default defineConfig({
  ...config,
  workers: 1,
  projects: [
    { ...CHROMIUM, testIgnore: REAL_TIME },
    { ...CHROMIUM, name: 'chromium in real time', testMatch: REAL_TIME, grep: /@gate/ },
  ],
});
