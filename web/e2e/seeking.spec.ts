import { DEV_PAGE, REAL_PAGE } from '../playwright.config';
import { expectNoGaps, listenIn, played } from './reports';
import { expect, ONE_BROWSER, test } from './test';

test(
  'closing the page during a save leaves a timeline that goes on',
  ONE_BROWSER,
  async ({ page }) => {
    await listenIn(page);
    await page.goto(DEV_PAGE);
    await page.getByRole('button', { name: /^Save a timeline/ }).click();
    const prepared = async () => Number.parseFloat(await page.locator('#prepared').innerText());
    await expect.poll(prepared, { intervals: [5] }).toBeGreaterThanOrEqual(1);
    await page.goto(REAL_PAGE);
    await expect(page.getByText('Going on from where your last visit ended.')).toBeVisible();
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await played(page, 1);
    await expectNoGaps(page);
  },
);
