import { DEV_PAGE, REAL_PAGE } from '../playwright.config';
import { listenIn, played } from './reports';
import { saveTimeline } from './saved';
import { expect, ONE_BROWSER, type Page, test } from './test';

/** Links to a scene, opened in the page with the real session. */

/** Holds a tempo of 77 beats a minute, among others. */
const FRAGMENT = '#BAAAQUSxkGQiv6Jimwe3IAcWQAAAZDISxkH0liVf8kazVVAAWM';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const status = (page: Page) => page.locator('.slot:not(.away) > span');
const tempo = (page: Page) => page.getByRole('slider', { name: 'Tempo' });

test(
  'a link opens its scene without a sound, and a reload does not open it again',
  ONE_BROWSER,
  async ({ page }) => {
    await page.goto(REAL_PAGE + FRAGMENT);
    await expect(status(page)).toHaveText('The shared scene is loaded.');
    await expect(tempo(page)).toHaveValue('77');
    expect(page.url()).toBe(REAL_PAGE);
    await expect(page.getByRole('heading', { name: 'Press play to begin' })).toBeVisible();
    await expect(button(page, 'Play')).toBeVisible();

    await page.reload();
    await expect(button(page, 'Your scenes')).toBeEnabled();
    await expect(status(page)).not.toHaveText(/shared scene/);
  },
);

test(
  'a link crossfades a timeline that goes on from the last visit',
  ONE_BROWSER,
  async ({ page }) => {
    await page.goto(DEV_PAGE);
    await saveTimeline(page);
    await page.goto(REAL_PAGE + FRAGMENT);

    await expect(status(page)).toHaveText('Crossfading to the shared scene.');
    await expect(tempo(page)).toHaveValue('77');
    await expect(button(page, 'Play')).toBeVisible();
    await button(page, 'Cancel').click();
    await expect(tempo(page)).toHaveValue('90');
  },
);

test(
  'a link that is pasted into the open tab can be cancelled like any scene',
  ONE_BROWSER,
  async ({ page }) => {
    await listenIn(page);
    await page.goto(REAL_PAGE);
    await button(page, 'Play').click();
    await played(page, 1);
    // Only the fragment differs, so the page stays.
    await page.goto(REAL_PAGE + FRAGMENT);
    await expect(status(page)).toHaveText('Crossfading to the shared scene.');
    await expect(tempo(page)).toHaveValue('77');
    await expect(button(page, 'Pause')).toBeVisible();
    expect(page.url()).toBe(REAL_PAGE);

    await button(page, 'Cancel').click();
    await expect(status(page)).toHaveText('Staying with Everyday.');
    await expect(tempo(page)).toHaveValue('60');
  },
);

test(
  'an address with anything else after the # opens the page as usual',
  ONE_BROWSER,
  async ({ page }) => {
    const address = REAL_PAGE + FRAGMENT.slice(0, -1);
    await page.goto(address);
    await expect(button(page, 'Your scenes')).toBeEnabled();
    await expect(tempo(page)).toHaveValue('60');
    await expect(status(page)).toHaveCount(0);
    await expect(button(page, 'Everyday')).toHaveAttribute('aria-pressed', 'true');
    expect(page.url()).toBe(address);
  },
);
