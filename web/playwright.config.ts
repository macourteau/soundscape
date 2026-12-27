import { join } from 'node:path';

import { defineConfig, devices } from '@playwright/test';

const port = Number(process.env.E2E_PORT ?? 47830);
const devPort = port + 1;
const listeningPort = port + 2;

/** The published page, served as a project page is: under a path, without special headers. */
export const PAGE = `http://localhost:${port}/soundscape/`;
/** The development page. */
export const DEV_PAGE = `http://localhost:${devPort}/dev/`;
/** The published page, beside the development page, which can prepare a saved timeline for it. */
export const REAL_PAGE = `http://localhost:${devPort}/`;
/** The page with a scripted session. */
export const SCRIPTED_PAGE = `http://localhost:${devPort}/scripted/`;
/** The listening tool with the session in `e2e/listening.json`. */
export const LISTENING_PAGE = `http://127.0.0.1:${listeningPort}/`;

/** Tests that need playback to keep up with real time. */
export const REAL_TIME =
  /(autoplay|failure|files|links|listening|page|playback|seeking|whole)\.spec\.ts/;

const session = join(import.meta.dirname, 'e2e/listening.json');

export const CHROMIUM = { name: 'chromium', use: devices['Desktop Chrome'] };

const BROWSERS = [
  CHROMIUM,
  { name: 'firefox', use: devices['Desktop Firefox'], grepInvert: /@one-browser/ },
  { name: 'webkit', use: devices['Desktop Safari'], grepInvert: /@one-browser/ },
];

export default defineConfig({
  testDir: 'e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  // Every browser is several busy processes. On small machines they take turns.
  workers: process.env.CI ? 1 : '25%',
  expect: { timeout: process.env.CI ? 20_000 : 5_000 },
  timeout: process.env.CI ? 90_000 : 30_000,
  reporter: 'list',
  projects: [
    ...BROWSERS.map((browser) => ({ ...browser, testIgnore: REAL_TIME })),
    // Many busy browsers at once cause gaps that a listener would never hear. These tests
    // therefore wait for the others, and each browser runs one at a time.
    ...BROWSERS.map((browser) => ({
      ...browser,
      name: `${browser.name} in real time`,
      testMatch: REAL_TIME,
      workers: 1,
      dependencies: BROWSERS.map(({ name }) => name),
    })),
  ],
  // Vite refuses a second server for one project unless told that it is meant.
  webServer: [
    {
      command: `vite preview --bypass-lock --strictPort --port ${port} --base /soundscape/`,
      url: PAGE,
    },
    {
      command: `vite preview --bypass-lock --strictPort --port ${devPort} --outDir dist-dev`,
      url: DEV_PAGE,
    },
    {
      command: `node listen/start.ts "${session}" --port ${listeningPort} --no-open`,
      url: LISTENING_PAGE,
    },
  ],
});
