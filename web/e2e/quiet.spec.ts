import { expect, type Page, test } from '@playwright/test';
import { openScripted, waitForStillness } from './scripted';

/** The page stays open for hours, so it must do little, and nothing when nobody can see it. */

/** Counts how often the timeline is drawn, and how often React changes the document. */
async function count(page: Page, milliseconds: number): Promise<{ drawn: number; changed: number }> {
  return page.evaluate(async (milliseconds) => {
    let [drawn, changed] = [0, 0];
    const timeline = document.querySelector<HTMLCanvasElement>('.stage canvas:not(.guess)');
    const context = timeline?.getContext('2d');
    if (!context) throw new Error('there is no timeline');
    context.clearRect = (...area) => {
      drawn++;
      CanvasRenderingContext2D.prototype.clearRect.apply(context, area);
    };
    const observer = new MutationObserver((records) => {
      changed += records.length;
    });
    observer.observe(document.body, { childList: true, characterData: true, subtree: true });
    await new Promise((resolve) => setTimeout(resolve, milliseconds));
    observer.disconnect();
    Reflect.deleteProperty(context, 'clearRect');
    return { drawn, changed };
  }, milliseconds);
}

test('playback draws a few times a second and leaves the document alone', async ({ page }) => {
  await openScripted(page, 'playing');
  await waitForStillness(page);
  const { drawn, changed } = await count(page, 3000);

  expect(drawn).toBeGreaterThanOrEqual(8);
  expect(drawn).toBeLessThanOrEqual(16);
  // The name of an instrument may change.
  expect(changed).toBeLessThanOrEqual(3);
});

test('without motion it draws once a second, and the controls open at once', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await openScripted(page, 'playing');
  expect((await count(page, 3000)).drawn).toBeLessThanOrEqual(4);

  const name = page.locator('.element').first();
  const places = new Set<number>();
  await page.getByRole('button', { name: 'More controls' }).click();
  for (let look = 0; look < 20; look++) {
    places.add((await name.boundingBox())?.x ?? 0);
    await page.waitForTimeout(25);
  }
  expect(places.size).toBeLessThanOrEqual(2);
});

test('a paused page does not draw', async ({ page }) => {
  await openScripted(page, 'playing');
  await page.getByRole('button', { name: 'Pause' }).click();
  await waitForStillness(page);

  expect((await count(page, 1500)).drawn).toBe(0);
});

test('a hidden page does not draw, and shows the present when it is back', async ({ page }) => {
  await openScripted(page, 'playing');
  const setHidden = (isHidden: boolean) =>
    page.evaluate((isHidden) => {
      Object.defineProperty(document, 'hidden', { value: isHidden, configurable: true });
      document.dispatchEvent(new Event('visibilitychange'));
    }, isHidden);
  await setHidden(true);
  expect((await count(page, 1500)).drawn).toBe(0);

  await setHidden(false);
  expect((await count(page, 1500)).drawn).toBeGreaterThan(2);
});
