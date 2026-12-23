import { expect, test, type Page } from '@playwright/test';
import { DEV_PAGE } from '../playwright.config';

/** Reads a measurement, without its unit. */
async function measured(page: Page, id: string): Promise<number> {
  return Number.parseFloat(await page.locator(`#${id}`).innerText());
}

function button(page: Page, name: string | RegExp) {
  return page.getByRole('button', { name, exact: true });
}

async function play(page: Page): Promise<void> {
  await button(page, 'Play').click();
  await expect.poll(() => measured(page, 'played')).toBeGreaterThanOrEqual(1);
}

/** Saves three minutes, with a change of tempo after half of them. */
async function prepare(page: Page): Promise<void> {
  await button(page, /^Save a timeline/).click();
  await expect(page.locator('#prepared')).toContainText('done', { timeout: 30_000 });
}

/** Pretends that the tab is hidden, or visible again. */
async function setHidden(page: Page, hidden: boolean): Promise<void> {
  await page.evaluate((value) => {
    Object.defineProperty(document, 'hidden', { value, configurable: true });
  }, hidden);
}

async function expectNoGaps(page: Page): Promise<void> {
  expect(await measured(page, 'gaps')).toBe(0);
  expect(await measured(page, 'lowest')).toBeGreaterThan(0);
}

test.beforeEach(async ({ page }) => {
  await page.goto(DEV_PAGE);
});

test('a saved timeline goes on, and any choice after a seek is carried out', async ({ page }) => {
  await prepare(page);
  await play(page);
  await expect(page.locator('#opening')).toHaveText('continued');
  await expect(page.locator('#saving')).toHaveText('yes');
  expect(await measured(page, 'position')).toBeGreaterThanOrEqual(180);
  await expect(page.getByLabel('Tempo')).toHaveValue('90');

  // The snapshot for this moment has to come from storage. Playback goes on meanwhile.
  await page.getByLabel('Go to second').fill('70');
  await button(page, 'Go').click();
  await expect(page.locator('#seek')).toContainText('to 70.0 s, asking, 100% ready');
  expect(await measured(page, 'position')).toBeGreaterThanOrEqual(180);
  await button(page, 'Go back to the settings from then').click();
  await expect.poll(() => measured(page, 'position')).toBeLessThan(90);
  expect(await measured(page, 'position')).toBeGreaterThanOrEqual(70);
  await expect(page.getByLabel('Tempo')).toHaveValue('60');
  await expect(page.locator('#offer')).toContainText('return to 18');

  await button(page, 'Return to where I was').click();
  await expect.poll(() => measured(page, 'position'), { timeout: 15_000 }).toBeGreaterThan(180);
  await expect(page.getByLabel('Tempo')).toHaveValue('90');
  await expect(page.locator('#offer')).toHaveText('none');
  await expectNoGaps(page);
});

test('a seek in a hidden tab replays, and offers the other choices later', async ({ page }) => {
  await prepare(page);
  await play(page);
  await setHidden(page, true);
  await button(page, 'Back 5 min').click();
  await expect.poll(() => measured(page, 'position'), { timeout: 15_000 }).toBeLessThan(60);
  await setHidden(page, false);
  await expect(page.locator('#offer')).toContainText('choose differently');
  await expect(page.getByLabel('Tempo')).toHaveValue('60');
  await button(page, 'Keep current settings').click();
  await expect(page.getByLabel('Tempo')).toHaveValue('90');
  expect(await measured(page, 'position')).toBeLessThan(60);
  await expect(page.getByLabel('Log')).toContainText('A branch starts');
  await expectNoGaps(page);
});

test('a seek while paused waits at the target', async ({ page }) => {
  await prepare(page);
  await play(page);
  await button(page, 'Pause').click();
  await expect(page.locator('#context')).toContainText('suspended');
  await page.waitForTimeout(100);
  await button(page, 'Back 1 min').click();
  await button(page, 'Back 1 min').click();
  await button(page, 'Replay my changes').click();
  await expect(page.getByLabel('Log')).toContainText(/Playback moves to 6\d/);
  await button(page, 'Play').click();
  await expect.poll(() => measured(page, 'position')).toBeLessThan(75);
  expect(await measured(page, 'position')).toBeGreaterThanOrEqual(60);
  expect(await measured(page, 'gaps')).toBe(0);
});

test('closing the page during a save leaves a timeline that goes on', async ({ page }) => {
  await button(page, /^Save a timeline/).click();
  await expect.poll(() => measured(page, 'prepared'), { intervals: [5] }).toBeGreaterThanOrEqual(1);
  await page.reload();
  await play(page);
  await expect(page.locator('#opening')).toHaveText('continued');
  await expectNoGaps(page);
});

test('after an engine update only the settings are kept', async ({ page }) => {
  await prepare(page);
  await page.evaluate(async () => {
    const request = <T>(request: IDBRequest<T>) =>
      new Promise<T>((resolve, reject) => {
        request.onsuccess = () => {
          resolve(request.result);
        };
        request.onerror = () => {
          reject(new Error('no answer'));
        };
      });
    const database = await request(indexedDB.open('soundscape'));
    const store = database.transaction('timeline', 'readwrite').objectStore('timeline');
    const saved = await request(store.get(0) as IDBRequest<object>);
    await request(store.put({ ...saved, build: 'another' }, 0));
    database.close();
  });
  await play(page);
  await expect(page.locator('#opening')).toHaveText('settingsKept');
  expect(await measured(page, 'position')).toBeLessThan(60);
  await expect(page.getByLabel('Tempo')).toHaveValue('90');
});

test('a second tab plays its own timeline and saves nothing', async ({ page, context }) => {
  await prepare(page);
  await play(page);
  const second = await context.newPage();
  await second.goto(DEV_PAGE);
  await play(second);
  await expect(second.locator('#saving')).toContainText('open in another tab');
  await expect(second.locator('#opening')).toHaveText('new');
  await expect(page.locator('#saving')).toHaveText('yes');
  await page.close();
  // The saved timeline was not touched.
  await second.reload();
  await play(second);
  await expect(second.locator('#opening')).toHaveText('continued');
});
