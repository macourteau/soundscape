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
