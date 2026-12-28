import { DEV_PAGE, REAL_PAGE } from '../playwright.config';
import { expectNoGaps, listenIn, played } from './reports';
import {
  pretendEngineUpdate,
  saveAsFirstVersion,
  saveTimeline,
  setHidden,
  storesOf,
} from './saved';
import { expect, GATE, ONE_BROWSER, type Page, test } from './test';

/** The page with the real session and player, from the first play to a visit another day. */

declare global {
  interface Window {
    mediaActions?: Partial<Record<MediaSessionAction, MediaSessionActionHandler | null>>;
  }
}

test.beforeEach(async ({ page }) => {
  await listenIn(page);
  // Shows what the media keys would do.
  await page.addInitScript(() => {
    const actions: NonNullable<Window['mediaActions']> = (window.mediaActions = {});
    navigator.mediaSession.setActionHandler = (action, handler) => {
      actions[action] = handler;
    };
  });
});

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const status = (page: Page) => page.locator('.slot:not(.away) > span');
const tempo = (page: Page) => page.getByRole('slider', { name: 'Tempo' });

/** The moment that is heard, in seconds, as a screen reader is told. */
async function position(page: Page): Promise<number> {
  const timeline = page.getByRole('slider', { name: /^Timeline/ });
  await timeline.blur();
  await timeline.focus();
  return Number(await timeline.getAttribute('aria-valuenow'));
}

async function pressMediaKey(page: Page, action: MediaSessionAction): Promise<void> {
  await page.evaluate((action) => {
    window.mediaActions?.[action]?.({ action });
  }, action);
}

test(
  'asks about a change that was made since, stays, goes back and returns',
  ONE_BROWSER,
  async ({ page }) => {
    await page.goto(REAL_PAGE);
    await button(page, 'Play').click();
    await played(page, 2);
    await tempo(page).fill('90');
    await expect(page.locator('.tempo .value')).toHaveText('90 beats a minute');
    await played(page, 4.5);

    await button(page, 'Back 30 seconds').click();
    const question = page.getByRole('group', { name: /^Go back \d+ s with which settings/ });
    await expect(question).toContainText('Since then you changed tempo.');
    await question.getByRole('button', { name: 'Stay where I am' }).click();
    // Everything goes on as if nothing was asked.
    await expect(question).toBeHidden();
    await played(page, 6);
    expect(await position(page)).toBeGreaterThanOrEqual(5);
    await expect(tempo(page)).toHaveValue('90');
    await expect(button(page, 'Return to where I was')).toBeHidden();

    // The next seek asks again.
    await button(page, 'Back 30 seconds').click();
    await question.getByRole('button', { name: 'Go back to the settings from then' }).click();
    await expect(status(page)).toHaveText(/^Fading to \d+ s back, with the settings from then\.$/);
    await expect(tempo(page)).toHaveValue('60');
    expect(await position(page)).toBeLessThan(5);

    await button(page, 'Return to where I was').click();
    await expect(status(page)).toHaveText('Back where you were.', { timeout: 15_000 });
    await expect(tempo(page)).toHaveValue('90');
    await expectNoGaps(page);
  },
);

test('stays, moves on, and goes to a scene and back', ONE_BROWSER, async ({ page }) => {
  await page.goto(REAL_PAGE);
  const temperature = page.locator('.temperature .value');
  await expect(button(page, 'Stay like this')).toBeDisabled();
  await button(page, 'Play').click();
  await played(page, 1);
  await button(page, 'Stay like this').click();
  await expect(temperature).toHaveText(/^set 42, now [12]?\d, 15 min left$/, { timeout: 15_000 });
  await button(page, 'Move on').click();
  await expect(temperature).toHaveText(/^set 42, now [5-9]\d$/, { timeout: 20_000 });

  await tempo(page).fill('90');
  await button(page, 'Everyday').click();
  await expect(tempo(page)).toHaveValue('60');
  await expect(status(page)).toHaveText('Crossfading to Everyday.');
  await button(page, 'Cancel').click();
  await expect(tempo(page)).toHaveValue('90');
  await expect(status(page)).toHaveText('Staying with Everyday.');
  await expectNoGaps(page);
});

test('goes on from the last visit, and reaches back into it', GATE, async ({ page }) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await expect(status(page)).toHaveText('Going on from where your last visit ended.');
  await expect(tempo(page)).toHaveValue('90');
  expect(await position(page)).toBe(180);

  await button(page, 'Play').click();
  await played(page, 1);
  await button(page, 'Back 1 minute').click();
  // The tempo was changed before that, so nothing is asked.
  await expect(status(page)).toHaveText('Fading to 1 min back.', { timeout: 15_000 });
  await button(page, 'Back 1 minute').click();
  await page.getByRole('button', { name: 'Keep current settings' }).click();
  await expect(status(page)).toHaveText(/with your current settings/, { timeout: 15_000 });
  await expect(tempo(page)).toHaveValue('90');
  expect(await position(page)).toBeLessThan(80);
  await expectNoGaps(page);
});

test('moves while it is paused, before the first play', ONE_BROWSER, async ({ page }) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Back 1 minute').click();

  await expect(status(page)).toHaveText('Fading to 1 min back.', { timeout: 15_000 });
  expect(await position(page)).toBe(120);
  await button(page, 'Play').click();
  await played(page, 1);
  expect(await position(page)).toBeGreaterThanOrEqual(121);
});

test('the media keys work, also while the tab is hidden', ONE_BROWSER, async ({ page }) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await expect(tempo(page)).toHaveValue('90');
  await pressMediaKey(page, 'play');
  await expect(button(page, 'Pause')).toBeVisible();
  await setHidden(page, true);
  for (let press = 0; press < 4; press++) {
    await pressMediaKey(page, 'previoustrack');
    // Every press goes on from where the one before leads, once the session has said so.
    await page.waitForTimeout(100);
  }
  await played(page, 3);
  // Nothing is shown in a hidden tab. It catches up once somebody looks.
  await setHidden(page, false);
  await expect(tempo(page)).toHaveValue('60');

  const offer = page.getByRole('group', { name: 'You went back 2 min while away' });
  await offer.getByRole('button', { name: 'Keep the settings from before' }).click();
  await expect(tempo(page)).toHaveValue('90');
  await expect(status(page)).toHaveText('Using the settings from before.');
  await expectNoGaps(page);
  await pressMediaKey(page, 'pause');
  await expect(button(page, 'Play')).toBeVisible();
});

test('plays on after the browser has stopped the sound, or shows that it is paused', async ({
  page,
}) => {
  const heard = () => page.evaluate(() => window.reports?.at(-1)?.playedFrames ?? 0);
  await page.goto(REAL_PAGE);
  await button(page, 'Play').click();
  await played(page, 1);
  await page.evaluate(() => window.context?.suspend());
  await played(page, 2.5);
  await expect(button(page, 'Pause')).toBeVisible();
  await expect(status(page)).toHaveCount(0);

  // This time asking for the sound does not bring it back.
  await page.evaluate(() => {
    if (window.context) window.context.resume = () => new Promise(() => undefined);
    return window.context?.suspend();
  });
  await expect(status(page)).toHaveText(
    'The audio device stopped the sound. Press play to continue.',
  );
  await expect(button(page, 'Play')).toBeVisible();
  expect(await page.evaluate(() => navigator.mediaSession.playbackState)).toBe('paused');
  const [moment, frames] = [await position(page), await heard()];

  await page.evaluate(() => {
    if (window.context) Reflect.deleteProperty(window.context, 'resume');
  });
  await button(page, 'Play').click();
  await expect(status(page)).toHaveCount(0);
  await played(page, frames / 48_000 + 1);
  // Nothing was skipped.
  const since = (await heard()) - frames;
  expect(Math.abs((await position(page)) - moment - since / 48_000)).toBeLessThan(1.5);
  await expectNoGaps(page);
});

test('says so when only the settings could be kept', ONE_BROWSER, async ({ page }) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await pretendEngineUpdate(page);
  await page.goto(REAL_PAGE);

  await expect(status(page)).toHaveText(/could not go on, so a new one begins with your settings/);
  await expect(tempo(page)).toHaveValue('90');
  await expect(button(page, 'Everyday')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByRole('heading', { name: 'Press play to begin' })).toBeVisible();
});

test('replaces the database of the first version', ONE_BROWSER, async ({ page }) => {
  // Any file of the page will do. This one opens no database.
  await page.goto(`${REAL_PAGE}licenses.txt`);
  await saveAsFirstVersion(page);
  await page.goto(REAL_PAGE);
  await expect(status(page)).toHaveText(/could not go on, so a new one begins with your settings/);
  await expect(tempo(page)).toHaveValue('90');
  await expect.poll(() => storesOf(page)).toEqual(['timeline']);
  await page.goto(REAL_PAGE);
  await expect(status(page)).toHaveText('Going on from where your last visit ended.');
});

test('goes on from the last visit if play is pressed at once', async ({ page }) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Play').click();
  await played(page, 1);
  const heard = (await page.evaluate(() => window.reports?.at(-1)?.playedFrames ?? 0)) / 48_000;
  // It waited for the sound and left nothing out.
  expect(Math.abs((await position(page)) - 180 - heard)).toBeLessThan(1.5);
  await expectNoGaps(page);
});

/** Runs this in the Worker before everything else, in every page that is opened from now on. */
async function prepareWorker(page: Page, run: () => void): Promise<void> {
  await page.route(/\/assets\/worker-[^/]*\.js$/, async (route) => {
    const response = await route.fetch();
    const body = `(${run.toString()})();\n${await response.text()}`;
    await route.fulfill({ response, body });
  });
}

test(
  'says that it prepares the sound, on a computer that takes long for it',
  ONE_BROWSER,
  async ({ page }) => {
    await page.goto(DEV_PAGE);
    await saveTimeline(page);
    await prepareWorker(page, () => {
      const instantiate = WebAssembly.instantiate.bind(WebAssembly);
      const slowly = async (
        code: BufferSource,
        imports?: WebAssembly.Imports,
      ): Promise<WebAssembly.WebAssemblyInstantiatedSource> => {
        const { module, instance } = await instantiate(code, imports);
        const { exports } = instance;
        const work = exports.livesession_work as (session: number) => unknown;
        const workSlowly = (session: number) => {
          const end = performance.now() + 0.5;
          while (performance.now() < end) continue;
          return work(session);
        };
        return { module, instance: { exports: { ...exports, livesession_work: workSlowly } } };
      };
      WebAssembly.instantiate = slowly as typeof WebAssembly.instantiate;
    });
    await page.goto(REAL_PAGE);
    await expect(status(page)).toHaveText('Going on from where your last visit ended.');
    const places = () =>
      page
        .locator('button, input, select')
        .evaluateAll((all) => all.map((one) => one.getBoundingClientRect().toJSON() as DOMRect));
    await button(page, 'Play').click();

    await expect(status(page)).toHaveText(
      'Preparing the sound, to go on from where your last visit ended.',
    );
    const before = await places();
    expect(await page.evaluate(() => window.reports?.at(-1)?.playedFrames ?? 0)).toBe(0);
    await expect(status(page)).toHaveText('Going on from where your last visit ended.', {
      timeout: 15_000,
    });
    expect(await places()).toEqual(before);
    await played(page, 1);
    await expectNoGaps(page);
  },
);

test('says so when the timeline cannot be saved any more', ONE_BROWSER, async ({ page }) => {
  await prepareWorker(page, () => {
    IDBObjectStore.prototype.put = () => {
      throw new Error('the disk is full');
    };
  });
  await page.goto(REAL_PAGE);
  await expect(status(page)).toHaveText(
    'This timeline is not saved, so it lasts until you close the page: the disk is full.',
  );
  await button(page, 'Play').click();
  await played(page, 1);
  await expectNoGaps(page);
});

test(
  'a second tab says that it does not save, and leaves the saved timeline alone',
  ONE_BROWSER,
  async ({ page, context }) => {
    await page.goto(DEV_PAGE);
    await saveTimeline(page);
    await page.goto(REAL_PAGE);
    await expect(status(page)).toHaveText('Going on from where your last visit ended.');
    const second = await context.newPage();
    await listenIn(second);
    await second.goto(REAL_PAGE);
    await expect(status(second)).toHaveText(
      'This timeline is not saved, so it lasts until you close the page: Soundscape is open in another tab.',
    );
    await expect(tempo(second)).toHaveValue('60');
    await button(second, 'Play').click();
    await played(second, 1);

    await page.close();
    await second.reload();
    await expect(status(second)).toHaveText('Going on from where your last visit ended.');
    expect(await position(second)).toBe(180);
  },
);
