import { samplesOf } from '../audio/memory-folder';
import type { Replay } from '../audio/wasm/soundscape_wasm';
import { DEV_PAGE, REAL_PAGE } from '../playwright.config';
import { download } from './downloads';
import { expectNoGaps, listenIn, paused, played } from './reports';
import { saveTimeline } from './saved';
import { expect, type Page, testWithFiles as test } from './test';

/** Exports and recordings of the page with the real session, down to the files that are downloaded. */

const RATE = 48_000;

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const cancelButton = (page: Page) => page.getByRole('button', { name: /^Cancel, \d+%$/ });

test.beforeEach(async ({ page }) => {
  await listenIn(page);
});

async function saveStretch(page: Page, manner: string, format: string): Promise<void> {
  await button(page, 'Save a stretch').click();
  await page.getByRole('radio', { name: manner }).check();
  await page.getByRole('button', { name: new RegExp(`^${format}`) }).click();
}

function loudest(samples: Float32Array): number {
  return samples.reduce((most, sample) => Math.max(most, Math.abs(sample)), 0);
}

/**
 * Whether a part is found anywhere in the whole, without a gap or anything twice. Both have two
 * channels.
 *
 * What is saved later is computed with more care than what is recorded, above all the reverb. So
 * they only have to be alike in every fifth of a second, which sounds from other moments are not:
 * those differ by twice their power.
 */
function holds(whole: Float32Array, part: Float32Array): boolean {
  const window = 2 * 9_600;
  // An odd number of frames, which no wave repeats after.
  const stride = 2 * 13;
  const windows: [start: number, power: number][] = [];
  for (let start = 0; start + window <= part.length; start += window) {
    let power = 0;
    for (let i = start; i < start + window; i += stride) power += (part[i] ?? NaN) ** 2;
    windows.push([start, power]);
  }
  const isAlike = (place: number) =>
    windows.every(([start, power]) => {
      let difference = 0;
      for (let i = start; i < start + window; i += stride) {
        difference += ((part[i] ?? NaN) - (whole[place + i] ?? NaN)) ** 2;
        if (difference > 0.5 * power) return false;
      }
      return true;
    });
  for (let place = 0; place + part.length <= whole.length; place += 2) {
    if (isAlike(place)) return true;
  }
  return false;
}

test('a stretch is downloaded as sound and as notes, and the timeline as a replay file', async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Play').click();
  await played(page, 1);

  // Saving can be cancelled, and begun again.
  await saveStretch(page, 'As heard', 'Audio');
  await cancelButton(page).click();
  await expect(page.getByText('Nothing was saved.')).toBeVisible();

  const [name, sound] = await download(page, () => saveStretch(page, 'As heard', 'Audio'));
  expect(name).toMatch(/^soundscape-\d{4}-\d\d-\d\d-\d{4}\.wav$/);
  await expect(page.getByText(new RegExp(`^Saved ${name}, 3 min( \\d s)?\\.$`))).toBeVisible();
  await expect(button(page, 'Save a stretch')).toBeVisible();
  const seconds = samplesOf(sound).length / 2 / RATE;
  expect(seconds).toBeGreaterThan(180);
  expect(seconds).toBeLessThan(200);

  const askForNotes = () => saveStretch(page, 'As a finished piece', 'MIDI');
  const [notesName, notes] = await download(page, askForNotes);
  expect(notesName).toMatch(/\.mid$/);
  expect(notes.subarray(0, 4).toString()).toBe('MThd');

  await button(page, 'Save a stretch').click();
  const askForReplay = () => page.getByRole('button', { name: /^Replay file/ }).click();
  const [replayName, text] = await download(page, askForReplay);
  expect(replayName).toMatch(/^soundscape-\d{4}-\d\d-\d\d-\d{4}\.json$/);
  const replay = JSON.parse(text.toString()) as Replay;
  // Also from before the page was opened.
  expect(replay.length / RATE).toBeGreaterThan(180);
  expect(replay).toMatchObject({ format: 1, scenes: [{ time: 0, name: 'Everyday' }] });
  await expectNoGaps(page);
});

/** Makes the page play the same piece every time, so that how sudden its sounds are is no accident. */
async function fixPiece(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const random = crypto.getRandomValues.bind(crypto);
    crypto.getRandomValues = (array) =>
      array instanceof Uint32Array ? array.fill(1) : random(array);
  });
}

test('a recording holds what was heard, across a pause and with a jump', async ({ page }) => {
  test.setTimeout(90_000);
  await fixPiece(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Record').click();
  await expect(page.getByText('Recording what you hear.')).toBeVisible();
  await played(page, 3);
  await button(page, 'Pause').click();
  await paused(page);
  await button(page, 'Play').click();
  await played(page, 5.5);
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
  expect(recorded.length / 2 / RATE).toBeGreaterThan(10);
  await expect(page.getByText('Did the file arrive?')).toBeVisible();

  // Both parts are the same as the timeline has them, without a gap or anything twice.
  await played(page, before / RATE + 8);
  const [, saved] = await download(page, () => saveStretch(page, 'As heard', 'Audio'));
  const timeline = samplesOf(saved);
  const at = (second: number) => 2 * Math.round(second * RATE);
  // The fades at the ends of the files take two seconds.
  const early = recorded.subarray(at(2.2), at(5.2));
  const late = recorded.subarray(recorded.length - at(2.6), recorded.length - at(2.1));
  expect(loudest(early)).toBeGreaterThan(0.001);
  expect(holds(timeline, early)).toBe(true);
  expect(holds(timeline.subarray(0, at(6)), late)).toBe(true);
  // Nor does the jump click.
  const steps = (samples: Float32Array) =>
    samples.map((sample, index) => sample - (samples[index - 2] ?? sample));
  expect(loudest(steps(recorded))).toBeLessThan(1.2 * loudest(steps(timeline)));
  await expectNoGaps(page);
});

/** Moves the pointer to a moment on the timeline, given in seconds. */
async function pointAt(page: Page, second: number): Promise<void> {
  const timeline = page.getByRole('slider', { name: /^Timeline/ });
  const box = await timeline.boundingBox();
  if (!box) throw new Error('there is no timeline');
  // From the present back to the moment.
  for (let x = box.x + box.width - 1; x > box.x; x--) {
    await page.mouse.move(x, box.y + box.height / 2);
    if (Number(await timeline.getAttribute('aria-valuenow')) === second) return;
  }
  throw new Error(`${second} s is not on the timeline`);
}

test('playback has no gap while a stretch is saved, a recording runs and a seek is prepared', async ({
  page,
}) => {
  // How long the export and the seek take depends on the machine. Only a gap is a failure.
  test.setTimeout(120_000);
  await page.goto(DEV_PAGE);
  await saveTimeline(page);
  await page.goto(REAL_PAGE);
  await button(page, 'Record').click();
  // A seek begins at a snapshot at least 10 seconds before its target, and there is one every 10
  // seconds. Just before 3 minutes, that makes nearly 20 seconds to be played.
  await played(page, 3);
  const done = download(page, async () => {
    await saveStretch(page, 'As a finished piece', 'Audio');
    await expect(cancelButton(page)).toBeVisible();
    await pointAt(page, 179);
    await page.mouse.down();
    await page.mouse.up();
    await expect(page.getByText(/^Fading to \d+ s back\.$/)).toBeVisible({ timeout: 30_000 });
    // The export went on around the seek, and is not done yet.
    await expect(cancelButton(page)).toBeVisible({ timeout: 100 });
  });
  const [, sound] = await done;
  expect(samplesOf(sound).length / 2 / RATE).toBeGreaterThan(181);
  await played(page, 6);
  await page.getByRole('button', { name: /^Stop/ }).click();
  await expect(button(page, 'Download')).toBeVisible();
  await expectNoGaps(page);
});

/** How many private files all pages have together. */
function countFiles(page: Page): Promise<number> {
  return page.evaluate(async () => {
    const count = async (folder: FileSystemDirectoryHandle): Promise<number> => {
      let files = 0;
      for await (const entry of folder.values()) {
        files += entry.kind === 'file' ? 1 : await count(entry);
      }
      return files;
    };
    return count(await navigator.storage.getDirectory());
  });
}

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

test('a recording is gone once it is discarded, or at the next visit', async ({ page }) => {
  await page.goto(REAL_PAGE);
  await button(page, 'Record').click();
  await played(page, 2);
  await page.getByRole('button', { name: /^Stop/ }).click();
  await expect(button(page, 'Discard')).toBeVisible();
  expect(await countFiles(page)).toBeGreaterThan(0);
  await button(page, 'Discard').click();
  await expect(page.getByText('Recording discarded.')).toBeVisible();
  await expect.poll(() => countFiles(page)).toBe(0);

  await button(page, 'Record').click();
  await expect(page.getByText('Recording what you hear.')).toBeVisible();
  await page.getByRole('button', { name: /^Stop/ }).click();
  await expect(page.getByText(/^Recorded \d+ s\.$/)).toBeVisible();
  await expectNoGaps(page);

  const [first] = await folders(page);
  expect(first).toBeDefined();
  page.on('dialog', (dialog) => void dialog.accept());
  // The browser gives up what belonged to the old page a little after the new one is there.
  await expect
    .poll(async () => {
      await page.reload();
      await expect(page.getByRole('slider', { name: 'Tempo' })).toHaveValue('60');
      return folders(page);
    })
    .not.toContain(first);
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
