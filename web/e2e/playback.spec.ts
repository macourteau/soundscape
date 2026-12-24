import { expect, test, type Page } from '@playwright/test';
import { DEV_PAGE } from '../playwright.config';

/** Reads a measurement, without its unit. */
async function measured(page: Page, id: string): Promise<number> {
  return Number.parseFloat(await page.locator(`#${id}`).innerText());
}

test.beforeEach(async ({ page }) => {
  await page.goto(DEV_PAGE);
});

test('plays without a gap while background work fills the spare time', async ({ page }) => {
  await page.getByLabel(/spare time/).check();
  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await expect.poll(() => measured(page, 'played'), { timeout: 15_000 }).toBeGreaterThanOrEqual(6);

  expect(await measured(page, 'gaps')).toBe(0);
  expect(await measured(page, 'missing')).toBe(0);
  expect(await measured(page, 'lowest')).toBeGreaterThan(0);
  expect(await measured(page, 'peak')).toBeGreaterThan(0.01);
  // Much more than live playback alone: the spare time was really used.
  expect(await measured(page, 'background')).toBeGreaterThan(30);
});

test('background work goes on while playback is paused', async ({ page }) => {
  await page.getByLabel(/spare time/).check();
  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await expect.poll(() => measured(page, 'played')).toBeGreaterThanOrEqual(1);
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(page.locator('#context')).toContainText('suspended');

  const played = await measured(page, 'played');
  const background = await measured(page, 'background');
  await page.waitForTimeout(1500);
  expect(await measured(page, 'played')).toBe(played);
  expect(await measured(page, 'background')).toBeGreaterThan(background + 10);

  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await expect.poll(() => measured(page, 'played')).toBeGreaterThan(played);
  expect(await measured(page, 'gaps')).toBe(0);
});

test('volume and commands change what is heard', async ({ page }) => {
  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await expect.poll(() => measured(page, 'peak')).toBeGreaterThan(0.01);
  await page.getByLabel('Volume').fill('0');
  await expect.poll(() => measured(page, 'peak')).toBe(0);
  await page.getByLabel('Drone on').uncheck();
  await expect(page.getByLabel('Log')).toContainText('noteOff');
  await expect(page.getByLabel('Log')).not.toContainText('Refused');
});

test('a pause fades the sound out and in again', async ({ page }) => {
  // Records how loud the page is, about 50 times a second.
  await page.addInitScript(() => {
    const heard: { time: number; peak: number }[] = [];
    Object.assign(window, { heard });
    // eslint-disable-next-line @typescript-eslint/unbound-method -- the proxy passes `this` on
    AudioNode.prototype.connect = new Proxy(AudioNode.prototype.connect, {
      apply(connect, from: AudioNode, to: [AudioNode]) {
        if (to[0] === from.context.destination) {
          const analyser = new AnalyserNode(from.context, { fftSize: 1024 });
          const samples = new Float32Array(analyser.fftSize);
          Reflect.apply(connect, from, [analyser]);
          setInterval(() => {
            analyser.getFloatTimeDomainData(samples);
            heard.push({ time: performance.now(), peak: Math.max(...samples.map(Math.abs)) });
          }, 20);
        }
        return Reflect.apply(connect, from, to) as unknown;
      },
    });
  });
  await page.goto(DEV_PAGE);
  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await expect.poll(() => measured(page, 'played'), { timeout: 15_000 }).toBeGreaterThanOrEqual(5);

  /** Presses a button and returns the loudest peaks of each tenth of a second that follows. */
  const press = (name: string) =>
    page.evaluate(async (name) => {
      const { heard } = window as unknown as { heard: { time: number; peak: number }[] };
      const start = performance.now();
      [...document.querySelectorAll('button')].find((b) => b.textContent === name)?.click();
      await new Promise((resolve) => setTimeout(resolve, 1500));
      return Array.from({ length: 15 }, (_, tenth) => {
        const within = heard.filter(({ time }) => Math.floor((time - start) / 100) === tenth);
        return Math.max(0, ...within.map(({ peak }) => peak));
      });
    }, name);

  const out = await press('Pause');
  const back = await press('Play');
  const level = Math.max(...back);
  // Still there after a fifth of a second, gone within a second.
  expect(Math.max(...out.slice(2, 4)), `out: ${out.join(' ')}`).toBeGreaterThan(level / 20);
  expect(Math.max(...out.slice(10)), `out: ${out.join(' ')}`).toBeLessThan(level / 50);
  expect(back[0], `in: ${back.join(' ')}`).toBeLessThan(level * 0.8);
});
