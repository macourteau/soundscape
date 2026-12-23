import { expect, test } from '@playwright/test';
import { REAL_PAGE } from '../playwright.config';

// Chrome lets a page that somebody listens to often make sound without a click.
test.use({ launchOptions: { args: ['--autoplay-policy=no-user-gesture-required'] } });
test.skip(({ browserName }) => browserName !== 'chromium', 'the flag belongs to Chromium');

test('nothing plays before the listener presses play', async ({ page }) => {
  await page.goto(REAL_PAGE);
  await expect(page.getByRole('slider', { name: 'Tempo' })).toHaveValue('60');
  await page.waitForTimeout(1500);
  await expect(page.getByRole('button', { name: 'Back 30 seconds' })).toBeDisabled();

  await page.getByRole('button', { name: 'Play', exact: true }).click();
  const timeline = page.getByRole('slider', { name: /^Timeline/ });
  await page.waitForTimeout(1500);
  await timeline.focus();
  // Started at zero, and running.
  expect(Number(await timeline.getAttribute('aria-valuenow'))).toBeLessThanOrEqual(2);
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
});
