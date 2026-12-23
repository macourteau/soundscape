import { expect, test } from '@playwright/test';
import type { PlayerReport } from '../audio/chunk-queue';
import { PAGE } from '../playwright.config';

declare global {
  interface Window {
    lastReport?: PlayerReport;
  }
}

test('the published page plays under a path, without special headers', async ({ page }) => {
  const outside: string[] = [];
  const problems: string[] = [];
  page.on('request', (request) => {
    if (!request.url().startsWith(PAGE) && !request.url().startsWith('data:')) {
      outside.push(request.url());
    }
  });
  page.on('pageerror', (error) => problems.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(message.text());
  });
  // Listens in on what the player reports to the page.
  await page.addInitScript(() => {
    window.AudioWorkletNode = class extends AudioWorkletNode {
      constructor(...args: ConstructorParameters<typeof AudioWorkletNode>) {
        super(...args);
        this.port.addEventListener('message', ({ data }: MessageEvent<PlayerReport>) => {
          window.lastReport = data;
        });
      }
    };
  });

  await page.goto(PAGE);
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(false);
  await page.getByRole('button', { name: 'Play' }).click();
  await page.waitForFunction(() => (window.lastReport?.playedFrames ?? 0) > 48_000);

  expect(await page.evaluate(() => window.lastReport?.gaps)).toBe(0);
  await expect(page.getByRole('button', { name: 'Pause' })).toBeVisible();
  await expect(page.locator('.slot:not(.away)')).toHaveCount(0);
  expect(outside).toEqual([]);
  expect(problems).toEqual([]);
});
