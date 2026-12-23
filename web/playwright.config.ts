import { defineConfig, devices } from '@playwright/test';

const port = Number(process.env.E2E_PORT ?? 47830);
const devPort = port + 1;

/** The published page, served as a project page is: under a path, without special headers. */
export const PAGE = `http://localhost:${port}/soundscape/`;
/** The development page. */
export const DEV_PAGE = `http://localhost:${devPort}/dev/`;
/** The published page, beside the development page, which can prepare a saved timeline for it. */
export const REAL_PAGE = `http://localhost:${devPort}/`;
/** The page with a scripted session. */
export const SCRIPTED_PAGE = `http://localhost:${devPort}/scripted/`;

export default defineConfig({
  testDir: 'e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  // Playback is measured in real time, so on small machines the browsers take turns.
  ...(process.env.CI ? { workers: 1 } : {}),
  reporter: 'list',
  projects: [
    { name: 'chromium', use: devices['Desktop Chrome'] },
    { name: 'firefox', use: devices['Desktop Firefox'] },
    { name: 'webkit', use: devices['Desktop Safari'] },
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
  ],
});
