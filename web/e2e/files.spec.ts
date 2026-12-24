import { readFile } from 'node:fs/promises';
import { samplesOf } from '../audio/memory-folder';
import type { Replay } from '../audio/wasm/soundscape_wasm';
import { DEV_PAGE, REAL_PAGE } from '../playwright.config';
import { expectNoGaps, listenIn, paused, played } from './reports';
import { saveTimeline, setHidden } from './saved';
import { test as base, expect, muteSpeakers, type Page } from './test';

/** Exports and recordings of the page with the real session, down to the files that are downloaded. */

const test = base.extend({
  // WebKit has private files only in a profile on disk.
  context: async ({ context, browserName, playwright, viewport }, use, testInfo) => {
    if (browserName !== 'webkit') {
      await use(context);
      return;
    }
    const folder = testInfo.outputPath('profile');
    const onDisk = await playwright.webkit.launchPersistentContext(folder, { viewport });
    await onDisk.addInitScript(muteSpeakers);
    await use(onDisk);
    await onDisk.close();
  },
});

const RATE = 48_000;

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const cancelButton = (page: Page) => page.getByRole('button', { name: /^Cancel, \d+%$/ });

test.beforeEach(async ({ page }) => {
  await listenIn(page);
});

/** Does something that ends in a download. Returns the name of the file and what is in it. */
async function download(page: Page, ask: () => Promise<void>): Promise<[string, Buffer]> {
  // An export takes as long as the machine needs.
  const started = page.waitForEvent('download', { timeout: 60_000 });
  await ask();
  const file = await started;
  return [file.suggestedFilename(), await readFile(await file.path())];
}

async function saveStretch(page: Page, manner: string, format: string): Promise<void> {
  await button(page, 'Save a stretch').click();
  await page.getByRole('radio', { name: manner }).check();
  await page.getByRole('button', { name: new RegExp(`^${format}`) }).click();
}

function loudest(samples: Float32Array): number {
  return samples.reduce((most, sample) => Math.max(most, Math.abs(sample)), 0);
}

/** The smallest difference between a part and any place in the whole. Both have two channels. */
function distance(part: Float32Array, whole: Float32Array): number {
  let smallest = Infinity;
  for (let place = 0; place + part.length <= whole.length; place += 2) {
    let largest = 0;
    for (let index = 0; index < part.length && largest < smallest; index++) {
      largest = Math.max(largest, Math.abs((part[index] ?? NaN) - (whole[place + index] ?? NaN)));
    }
    smallest = Math.min(smallest, largest);
  }
  return smallest;
}

test('a stretch is downloaded as sound and as notes', async ({ page }) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Play').click();
  await played(page, 1);

  const [name, sound] = await download(page, () => saveStretch(page, 'As heard', 'Audio'));
  expect(name).toMatch(/^soundscape-\d{4}-\d\d-\d\d-\d{4}\.wav$/);
  await expect(page.getByText(new RegExp(`^Saved ${name}, 3 min( \\d s)?\\.$`))).toBeVisible();
  await expect(button(page, 'Save a stretch')).toBeVisible();
  const seconds = samplesOf(sound).length / 2 / RATE;
  expect(seconds).toBeGreaterThan(180);
  expect(seconds).toBeLessThan(200);

  const ask = () => saveStretch(page, 'As a finished piece', 'MIDI');
  const [notesName, notes] = await download(page, ask);
  expect(notesName).toMatch(/\.mid$/);
  expect(notes.subarray(0, 4).toString()).toBe('MThd');
  await expectNoGaps(page);
});

test('a replay file tells everything since the start, also after a reload', async ({ page }) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Play').click();
  await played(page, 1);
  await button(page, 'Save a stretch').click();
  const ask = () => page.getByRole('button', { name: /^Replay file/ }).click();
  const [name, text] = await download(page, ask);
  expect(name).toMatch(/^soundscape-\d{4}-\d\d-\d\d-\d{4}\.json$/);
  const replay = JSON.parse(text.toString()) as Replay;
  expect(replay.length / RATE).toBeGreaterThan(180);
  expect(replay).toMatchObject({ format: 1, scenes: [{ time: 0, name: 'Everyday' }] });
  await expectNoGaps(page);
});

test('a recording holds what was heard, across a pause and with a jump', async ({ page }) => {
  test.setTimeout(90_000);
  await page.goto(REAL_PAGE);
  await button(page, 'Record').click();
  await expect(page.getByText('Recording what you hear.')).toBeVisible();
  await played(page, 4);
  await button(page, 'Pause').click();
  await paused(page);
  await button(page, 'Play').click();
  await played(page, 10);
  // Playback moves without a fade while it is paused.
  await button(page, 'Pause').click();
  await paused(page);
  await button(page, 'Back 30 seconds').click();
  await expect(page.getByText(/^Fading to \d+ s back\.$/)).toBeVisible();
  const before = await page.evaluate(() => window.reports?.at(-1)?.playedFrames ?? 0);
  await button(page, 'Play').click();
  await played(page, before / RATE + 5);
  await page.getByRole('button', { name: /^Stop/ }).click();
  await expect(page.getByText(/^Recorded \d+ s\.$/)).toBeVisible();

  const [name, sound] = await download(page, () => button(page, 'Download').click());
  expect(name).toMatch(/\.wav$/);
  const recorded = samplesOf(sound);
  expect(recorded.length / 2 / RATE).toBeGreaterThan(14);
  await expect(page.getByText('Did the file arrive?')).toBeVisible();

  // Both parts are the same as the timeline has them, without a gap or anything twice.
  await played(page, before / RATE + 12);
  const [, saved] = await download(page, () => saveStretch(page, 'As heard', 'Audio'));
  const timeline = samplesOf(saved);
  const at = (second: number) => 2 * Math.round(second * RATE);
  // The fades at the ends of the files take two seconds.
  const early = recorded.subarray(at(3), at(8.5));
  const late = recorded.subarray(recorded.length - at(2.6), recorded.length - at(2.1));
  expect(loudest(early)).toBeGreaterThan(0.001);
  expect(distance(early, timeline)).toBeLessThan(1e-6);
  expect(distance(late, timeline.subarray(0, at(6)))).toBeLessThan(1e-6);
  // Nor does the jump click.
  const steps = (samples: Float32Array) =>
    samples.map((sample, index) => sample - (samples[index - 2] ?? sample));
  expect(loudest(steps(recorded))).toBeLessThan(1.2 * loudest(steps(timeline)));
  await expectNoGaps(page);
});

test('playback has no gap while a stretch is saved, a recording runs and a seek is prepared', async ({
  page,
}) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Record').click();
  await played(page, 1);
  const done = download(page, async () => {
    await saveStretch(page, 'As a finished piece', 'Audio');
    await expect(cancelButton(page)).toBeVisible();
    // The snapshot for this is in storage, and most of a minute has to be played from there.
    await setHidden(page, true);
    await button(page, 'Back 1 minute').click();
    await setHidden(page, false);
  });
  const [, sound] = await done;
  expect(samplesOf(sound).length / 2 / RATE).toBeGreaterThan(181);
  await played(page, 6);
  await page.getByRole('button', { name: /^Stop/ }).click();
  await expect(button(page, 'Download')).toBeVisible();
  await expectNoGaps(page);
});

test('saving can be cancelled, and begun again', async ({ page }) => {
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Back 30 seconds').click();
  await saveStretch(page, 'As heard', 'Audio');
  await cancelButton(page).click();
  await expect(page.getByText('Nothing was saved.')).toBeVisible();

  const [name] = await download(page, () => saveStretch(page, 'As heard', 'MIDI'));
  expect(name).toMatch(/\.mid$/);
});

/** The folders that pages have for their files. */
function folders(page: Page): Promise<string[]> {
  return page.evaluate(async () => {
    const root = await navigator.storage.getDirectory();
    const all = await root.getDirectoryHandle('soundscape', { create: true });
    const names: string[] = [];
    for await (const name of all.keys()) names.push(name);
    return names;
  });
}

test('the files of a closed page are removed at the next visit', async ({ page }) => {
  await page.goto(REAL_PAGE);
  await expect.poll(async () => (await folders(page)).length).toBe(1);
  const [first] = await folders(page);
  // The browser gives up what belonged to the old page a little after the new one is there.
  await expect
    .poll(async () => {
      await page.reload();
      await expect(page.getByRole('slider', { name: 'Tempo' })).toHaveValue('60');
      return (await folders(page)).includes(first ?? '');
    })
    .toBe(false);
});

test('a second page leaves the recording of the first alone', async ({ page, context }) => {
  await page.goto(REAL_PAGE);
  await button(page, 'Record').click();
  await played(page, 3);
  const [first] = await folders(page);

  const second = await context.newPage();
  await second.goto(REAL_PAGE);
  // Its own folder is made just before the abandoned ones are removed.
  await expect.poll(async () => (await folders(second)).length).toBeGreaterThan(1);
  await second.waitForTimeout(500);
  expect(await folders(second)).toContain(first);
  await second.close();

  await page.bringToFront();
  await page.getByRole('button', { name: /^Stop/ }).click();
  const [, sound] = await download(page, () => button(page, 'Download').click());
  expect(samplesOf(sound).length / 2 / RATE).toBeGreaterThan(2.5);
});
