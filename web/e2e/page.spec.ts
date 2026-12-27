import { samplesOf } from '../audio/memory-folder';
import { PAGE } from '../playwright.config';
import { download } from './downloads';
import { expectNoGaps, listenIn, played } from './reports';
import { expect, GATE, type Page, testWithFiles as test } from './test';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const tempo = (page: Page) => page.getByRole('slider', { name: 'Tempo' });

test(
  'the published page plays, seeks, saves and goes on after a reload',
  GATE,
  async ({ page }) => {
    const outside: string[] = [];
    const problems: string[] = [];
    page.on('request', (request) => {
      const url = request.url();
      if (!url.startsWith(PAGE) && !/^(data|blob):/.test(url)) outside.push(url);
    });
    page.on('pageerror', (error) => problems.push(error.message));
    page.on('console', (message) => {
      if (message.type() === 'error') problems.push(message.text());
    });

    await listenIn(page);
    await page.goto(PAGE);
    // It is served under a path, without special headers.
    expect(await page.evaluate(() => crossOriginIsolated)).toBe(false);
    await button(page, 'Play').click();
    await played(page, 3);
    await expect(button(page, 'Pause')).toBeVisible();
    // Nothing has gone wrong that it would tell.
    await expect(page.locator('.slot:not(.away)')).toHaveCount(0);
    await tempo(page).fill('90');
    await played(page, 5);

    await button(page, 'Save a stretch').click();
    const ask = () => page.getByRole('button', { name: /^Audio/ }).click();
    const [name, sound] = await download(page, ask);
    expect(name).toMatch(/\.wav$/);
    expect(samplesOf(sound).some((sample) => Math.abs(sample) > 0.01)).toBe(true);

    await button(page, 'Back 30 seconds').click();
    await page.getByRole('button', { name: 'Go back to the settings from then' }).click();
    await expect(
      page.getByText(/^Fading to \d+ s back, with the settings from then\.$/),
    ).toBeVisible();
    await expect(tempo(page)).toHaveValue('60');
    await expectNoGaps(page);

    await page.reload();
    await expect(page.getByText('Going on from where your last visit ended.')).toBeVisible();
    await button(page, 'Play').click();
    await played(page, 1);
    await expectNoGaps(page);
    expect(outside).toEqual([]);
    expect(problems).toEqual([]);
  },
);
