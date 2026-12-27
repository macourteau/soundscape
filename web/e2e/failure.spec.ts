import type { Replay } from '../audio/wasm/soundscape_wasm';
import { DEV_PAGE, REAL_PAGE } from '../playwright.config';
import { download } from './downloads';
import { expectNoGaps, listenIn, played } from './reports';
import { saveTimeline } from './saved';
import { expect, ONE_BROWSER, type Page, testWithFiles as test } from './test';

/** What a listener can do when the engine fails, with the real session. */

const RATE = 48_000;

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const tempo = (page: Page) => page.getByRole('slider', { name: 'Tempo' });
const failure = (page: Page) => page.getByRole('group', { name: 'The sound has stopped working' });
const choice = (page: Page, name: string) =>
  failure(page).getByRole('button', { name: new RegExp(`^${name}`) });

/** Runs in the Worker: the engine fails at a moment, and like after a panic, nothing works then. */
function failAt(moment: number): void {
  let isBroken = false;
  type Exports = Record<string, unknown> & { livesession_time: (session: number) => number };
  const wrap = (exports: Exports) =>
    Object.fromEntries(
      Object.entries(exports).map(([name, value]) => {
        if (typeof value !== 'function') return [name, value];
        const run = value as (...args: number[]) => unknown;
        const guarded = (...args: number[]) => {
          if (isBroken) throw new Error(`${name} was called after the failure`);
          if (name === 'livesession_render' && exports.livesession_time(args[0] ?? 0) >= moment) {
            isBroken = true;
            throw new Error('provoked by the test');
          }
          return run(...args);
        };
        return [name, guarded];
      }),
    );
  const instantiate = WebAssembly.instantiate.bind(WebAssembly);
  const provoke = async (code: BufferSource, imports?: WebAssembly.Imports) => {
    const { module, instance } = await instantiate(code, imports);
    return { module, instance: { exports: wrap(instance.exports as Exports) } };
  };
  WebAssembly.instantiate = provoke as typeof WebAssembly.instantiate;
}

/** Makes the engine fail at this second of the timeline in every page that is opened from now on. */
async function provokeFailure(page: Page, second: number): Promise<void> {
  await page.route(/\/assets\/worker-[^/]*\.js$/, async (route) => {
    const response = await route.fetch();
    const body = `(${failAt.toString()})(${second * RATE});\n${await response.text()}`;
    await route.fulfill({ response, body });
  });
}

/** Starts a new piece, and checks that it plays and is there after a reload. */
async function startNewPiece(page: Page): Promise<void> {
  await choice(page, 'Start a new piece').click();
  await expect(
    page.getByText('The saved timeline could not go on, so a new one begins with your settings.'),
  ).toBeVisible();
  await expect(failure(page)).toHaveCount(0);
  await button(page, 'Play').click();
  await played(page, 1);
  await expectNoGaps(page);
  await page.reload();
  await expect(page.getByText('Going on from where your last visit ended.')).toBeVisible();
  await button(page, 'Play').click();
  await played(page, 1);
}

test.beforeEach(async ({ page }) => {
  await listenIn(page);
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
});

test('a failure leaves the recording, a report, and a new piece', async ({ page }) => {
  test.setTimeout(60_000);
  await provokeFailure(page, 183);
  await page.clock.install();
  await page.goto(REAL_PAGE);
  await expect(tempo(page)).toHaveValue('90');
  await button(page, 'Record').click();
  await played(page, 1);
  await tempo(page).fill('75');

  // The recording comes first, because it is lost with the page.
  await expect(page.getByText('The sound has stopped working.')).toBeVisible();
  await expect(page.getByText('The recording ended with the sound.')).toBeVisible();
  // As long as that message stays.
  await page.clock.runFor(7000);
  await expect(button(page, 'Discard')).toBeVisible();
  const [, recording] = await download(page, () => button(page, 'Download').click());
  expect(recording.length).toBeGreaterThan(RATE);
  await expect(page.getByText('Did the file arrive?')).toBeVisible();
  await expect(failure(page)).toHaveCount(0);
  await button(page, 'Discard').click();

  await expect(choice(page, 'Reload')).toBeVisible();
  const [name, text] = await download(page, () => choice(page, 'Save a report').click());
  await expect(choice(page, 'Save a report')).toContainText(`Look for ${name} in your downloads.`);
  const report = JSON.parse(text.toString()) as Replay;
  expect(Object.keys(report).sort()).toEqual(
    // Nothing about the browser or the listener.
    [
      'changes',
      'engine',
      'failure',
      'format',
      'length',
      'samplesPerSecond',
      'scenes',
      'seed',
      'settings',
    ],
  );
  expect(report.scenes).toEqual([]);
  expect(report.failure?.reason).toBe('provoked by the test');
  const time = report.failure?.time ?? 0;
  expect(Math.abs(time / RATE - 183)).toBeLessThan(0.03);
  // The last change came after the last save.
  const changes = report.changes.map(({ change }) => change);
  expect(changes).toEqual([{ set: { tempo: 90_000 } }, { set: { tempo: 75_000 } }]);

  await page.unrouteAll();
  await startNewPiece(page);
  await expect(tempo(page)).toHaveValue('75');
});

test(
  'a timeline that fails while it is opened makes room for a new piece',
  ONE_BROWSER,
  async ({ page }) => {
    await provokeFailure(page, 180);
    await page.goto(REAL_PAGE);
    await expect(choice(page, 'Reload')).toBeVisible();
    // It was opened, but it does not go on.
    await expect(page.getByText('The sound has stopped working.')).toBeVisible();
    await choice(page, 'Reload').click();
    await expect(choice(page, 'Reload')).toBeVisible();
    const [, text] = await download(page, () => choice(page, 'Save a report').click());
    const report = JSON.parse(text.toString()) as Replay;
    expect(report.failure?.time).toBeGreaterThanOrEqual(180 * RATE);

    // The failure lies in the timeline, so another one does not meet it.
    await startNewPiece(page);
    await expect(tempo(page)).toHaveValue('90');
  },
);

test('without an engine there is no report, but a new piece', ONE_BROWSER, async ({ page }) => {
  await page.route(/\.wasm$/, (route) => route.abort());
  await page.goto(REAL_PAGE);
  await expect(choice(page, 'Save a report')).toBeDisabled();
  await expect(choice(page, 'Save a report')).toContainText('the timeline could not be read');
  await page.unrouteAll();
  await startNewPiece(page);
  await expect(tempo(page)).toHaveValue('90');
});

test(
  'beside another tab, a new piece does not promise the settings',
  ONE_BROWSER,
  async ({ page, context }) => {
    // Only one tab can save. The other one has nowhere to keep its settings for a reload.
    await page.goto(REAL_PAGE);
    await expect(tempo(page)).toHaveValue('90');
    const second = await context.newPage();
    await provokeFailure(second, 1);
    await second.goto(REAL_PAGE);
    await expect(second.getByText('Soundscape is open in another tab')).toBeVisible();
    await button(second, 'Play').click();

    await expect(choice(second, 'Start a new piece')).toContainText('perhaps your settings too');
  },
);
