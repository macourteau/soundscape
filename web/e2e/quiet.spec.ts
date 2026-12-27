import { setHidden } from './saved';
import { openScripted, pressControls, waitForStillness } from './scripted';
import { expect, ONE_BROWSER, type Page, test } from './test';

/**
 * The page stays open for hours, so it must do little, and nothing when nobody can see it. The
 * clock of these tests stands still between their steps, so a slow machine counts the same.
 */

test.beforeEach(async ({ page }) => {
  await page.clock.install();
});

/** Stops the clock a few seconds from here, when everything has come to rest. */
async function stopClock(page: Page): Promise<void> {
  await waitForStillness(page);
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 5000);
  await page.clock.runFor(1000);
}

/** Counts how often the timeline is drawn, and how often React changes the document. */
async function count(
  page: Page,
  milliseconds: number,
): Promise<{ drawn: number; changed: number }> {
  const counts = await page.evaluateHandle(() => {
    const counts = { drawn: 0, changed: 0 };
    const timeline = document.querySelector<HTMLCanvasElement>('.stage canvas:not(.guess)');
    const context = timeline?.getContext('2d');
    if (!context) throw new Error('there is no timeline');
    context.clearRect = (...area) => {
      counts.drawn++;
      CanvasRenderingContext2D.prototype.clearRect.apply(context, area);
    };
    const observer = new MutationObserver((records) => {
      counts.changed += records.length;
    });
    observer.observe(document.body, { childList: true, characterData: true, subtree: true });
    return counts;
  });
  await page.clock.runFor(milliseconds);
  return counts.jsonValue();
}

test(
  'playback draws a few times a second and leaves the document alone',
  ONE_BROWSER,
  async ({ page }) => {
    await openScripted(page, 'playing');
    await stopClock(page);
    const { drawn, changed } = await count(page, 3000);

    expect(drawn).toBeGreaterThanOrEqual(8);
    expect(drawn).toBeLessThanOrEqual(16);
    // The name of an instrument may change.
    expect(changed).toBeLessThanOrEqual(3);
  },
);

test(
  'without motion it draws once a second, and the controls open at once',
  ONE_BROWSER,
  async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openScripted(page, 'playing');
    await stopClock(page);
    const { drawn } = await count(page, 3000);
    expect(drawn).toBeGreaterThanOrEqual(2);
    expect(drawn).toBeLessThanOrEqual(4);

    await page.clock.resume();
    const lefts = (await pressControls(page, 1)).map(({ names }) => names[0]?.left);
    expect(new Set(lefts).size).toBe(2);
  },
);

test(
  'a page that is paused or hidden does not draw, until it is back',
  ONE_BROWSER,
  async ({ page }) => {
    await openScripted(page, 'playing');
    await setHidden(page, true);
    await stopClock(page);
    expect((await count(page, 1500)).drawn).toBe(0);

    await setHidden(page, false);
    expect((await count(page, 1500)).drawn).toBeGreaterThan(2);

    await page.getByRole('button', { name: 'Pause' }).click();
    await page.clock.runFor(1000);
    expect((await count(page, 1500)).drawn).toBe(0);
  },
);
