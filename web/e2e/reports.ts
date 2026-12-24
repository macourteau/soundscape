import { expect, type Page } from '@playwright/test';
import type { PlayerReport } from '../audio/chunk-queue';

declare global {
  interface Window {
    reports?: PlayerReport[];
    context?: BaseAudioContext;
  }
}

/** Listens in on what the player reports to the page. Call it before the page is opened. */
export async function listenIn(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const reports: PlayerReport[] = (window.reports = []);
    window.AudioWorkletNode = class extends AudioWorkletNode {
      constructor(...args: ConstructorParameters<typeof AudioWorkletNode>) {
        super(...args);
        window.context = args[0];
        this.port.addEventListener('message', ({ data }: MessageEvent<PlayerReport>) => {
          reports.push(data);
        });
      }
    };
  });
}

/** Waits until this much was played since the page was opened. */
export async function played(page: Page, seconds: number): Promise<void> {
  await page.waitForFunction(
    (frames) => (window.reports?.at(-1)?.playedFrames ?? 0) >= frames,
    seconds * 48_000,
  );
}

/** Waits until a press of the pause button has had its effect. */
export async function paused(page: Page): Promise<void> {
  await page.waitForFunction(() => window.context?.state === 'suspended');
}

export async function expectNoGaps(page: Page): Promise<void> {
  const reports = await page.evaluate(() => window.reports ?? []);
  expect(reports.at(-1)?.gaps).toBe(0);
  expect(Math.min(...reports.map((report) => report.lowestReserveFrames))).toBeGreaterThan(0);
}
