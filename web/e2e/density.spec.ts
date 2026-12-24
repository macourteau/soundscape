import { openScripted, SIZES } from './scripted';
import { expect, type Page, test } from './test';

test.skip(({ browserName }) => browserName !== 'chromium', 'only Chromium can change its density');

declare global {
  interface Window {
    queries?: MediaQueryList[];
  }
}

/** Keeps every question that the page asks about its density, for `changeDensity`. */
function keepQueries(): void {
  const queries: MediaQueryList[] = (window.queries = []);
  const original = window.matchMedia.bind(window);
  window.matchMedia = (text) => {
    const query = original(text);
    if (text.includes('resolution')) queries.push(query);
    return query;
  };
}

/** What another display does to a window that keeps its size. */
async function changeDensity(page: Page, deviceScaleFactor: number): Promise<void> {
  const session = await page.context().newCDPSession(page);
  const metrics = { ...SIZES.wide, deviceScaleFactor, mobile: false };
  await session.send('Emulation.setDeviceMetricsOverride', metrics);
  // An emulated display changes the density without the event that a real one causes.
  await page.evaluate(() => window.queries?.at(-1)?.dispatchEvent(new Event('change')));
}

/** Pixels that the timeline's canvases have for each pixel of the page. */
function densities(page: Page): Promise<number[]> {
  return page
    .locator('.stage canvas')
    .evaluateAll((canvases) =>
      (canvases as HTMLCanvasElement[]).map(({ width, clientWidth }) => width / clientWidth),
    );
}

test.use({ viewport: SIZES.wide });

for (const state of ['first', 'playing']) {
  test(`the timeline follows the density of the display: ${state}`, async ({ page }) => {
    await page.addInitScript(keepQueries);
    await openScripted(page, state);
    for (const density of [2, 1]) {
      await changeDensity(page, density);
      await expect.poll(() => densities(page)).toEqual([density, density]);
    }
  });
}
