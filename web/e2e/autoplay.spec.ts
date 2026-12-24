import { REAL_PAGE } from '../playwright.config';
import { listenIn, played } from './reports';
import { expect, test } from './test';

// Chrome lets a page that somebody listens to often make sound without a click.
test.use({ launchOptions: { args: ['--autoplay-policy=no-user-gesture-required'] } });
test.skip(({ browserName }) => browserName !== 'chromium', 'the flag belongs to Chromium');

test('nothing plays before the listener presses play', async ({ page }) => {
  await listenIn(page);
  await page.goto(REAL_PAGE);
  await expect(page.getByRole('slider', { name: 'Tempo' })).toHaveValue('60');
  // Sound that starts by itself is on its way after a tenth of this.
  await page.waitForTimeout(500);
  expect(await page.evaluate(() => window.context?.state)).toBe('suspended');
  expect(await page.evaluate(() => window.reports?.at(-1)?.playedFrames ?? 0)).toBe(0);
  await expect(page.getByRole('button', { name: 'Back 30 seconds' })).toBeDisabled();

  await page.getByRole('button', { name: 'Play', exact: true }).click();
  const timeline = page.getByRole('slider', { name: /^Timeline/ });
  await played(page, 1);
  await timeline.focus();
  // Started at zero, and running.
  expect(Number(await timeline.getAttribute('aria-valuenow'))).toBeLessThanOrEqual(2);
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
});
