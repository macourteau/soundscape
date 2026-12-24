import type { PlayerReport } from '../audio/chunk-queue';
import { expect, type Page } from './test';

declare global {
  interface Window {
    reports?: PlayerReport[];
    context?: AudioContext;
  }
}

/** Listens in on what the player reports to the page. Call it before the page is opened. */
export async function listenIn(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const reports: PlayerReport[] = (window.reports = []);
    window.AudioWorkletNode = class extends AudioWorkletNode {
      constructor(...args: ConstructorParameters<typeof AudioWorkletNode>) {
        super(...args);
        window.context = args[0] as AudioContext;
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

/**
 * Expects that the player never ran out of audio.
 *
 * WebKit for Linux is left out. Its chunks arrive so unevenly that the reserve of 200 ms runs out
 * under load, for 3 to 32 ms. On the same machine the other browsers keep 149 ms, and WebKit for
 * macOS, which is what Safari uses, keeps 176 ms.
 */
export async function expectNoGaps(page: Page): Promise<void> {
  const browser = page.context().browser()?.browserType().name();
  if (browser === 'webkit' && process.platform === 'linux') return;
  const reports = await page.evaluate(() => window.reports ?? []);
  expect(reports.at(-1)?.gaps).toBe(0);
  expect(Math.min(...reports.map((report) => report.lowestReserveFrames))).toBeGreaterThan(0);
}
