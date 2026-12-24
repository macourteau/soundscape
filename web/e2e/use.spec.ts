import { SCRIPTED_PAGE } from '../playwright.config';
import { allowClipboard, readClipboard, writeClipboard } from './clipboard';
import { openScripted, SIZES, usableSliders } from './scripted';
import { expect, type Page, test } from './test';

const STATES = ['first', 'playing', 'more', 'ask', 'returned', 'recording', 'failed', 'unreadable'];

const status = (page: Page) => page.locator('.slot:not(.away) > span');

test('play starts, and the space bar pauses', async ({ page }) => {
  await openScripted(page, 'first');
  await expect(page.getByRole('button', { name: 'Back 30 seconds' })).toBeDisabled();
  await page.getByRole('button', { name: 'Play' }).click();
  await expect(page.getByRole('button', { name: 'Back 30 seconds' })).toBeEnabled();
  await page.getByRole('button', { name: 'Pause' }).blur();
  await page.keyboard.press('Space');

  await expect(page.getByRole('button', { name: 'Play' })).toBeVisible();
});

for (const [choice, message] of [
  ['Replay my changes', 'Fading to 5 min back.'],
  ['Keep current settings', 'Fading to 5 min back, with your current settings.'],
  ['Go back to the settings from then', 'Fading to 5 min back, with the settings from then.'],
] as const) {
  test(`a seek asks about the settings: ${choice}`, async ({ page }) => {
    await openScripted(page, 'playing');
    // Safari gives no focus to a button that is clicked.
    await page.getByRole('button', { name: 'Back 5 minutes' }).press('Enter');
    const question = page.getByRole('group', { name: 'Go back 5 min with which settings?' });
    await expect(question).toContainText('Since then you changed noise.');
    await expect(question.getByRole('button', { name: 'Replay my changes' })).toBeFocused();
    await question.getByRole('button', { name: choice }).click();

    await expect(question).toBeHidden();
    await expect(status(page)).toHaveText(message);
    await expect(page.getByRole('button', { name: 'Return to where I was' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Back 5 minutes' })).toBeFocused();
  });
}

test('leaving the question leaves everything as it was', async ({ page }) => {
  await openScripted(page, 'ask');
  await page.getByRole('button', { name: 'Stay where I am' }).click();

  await expect(page.getByRole('group', { name: /which settings/ })).toBeHidden();
  await expect(page.getByRole('button', { name: 'Return to where I was' })).toBeHidden();
});

test('after a seek in a hidden tab the choices speak of before', async ({ page }) => {
  await openScripted(page, 'returned');
  const offer = page.getByRole('group', { name: 'You went back 10 min while away' });
  await expect(offer.getByRole('button', { name: 'Keep the settings from before' })).toBeVisible();
  await offer.getByRole('button', { name: 'Return to where I was' }).click();

  await expect(offer).toBeHidden();
  await expect(status(page)).toHaveText('Back where you were.');
});

test('a click on the timeline goes there, and keys do too', async ({ page }) => {
  await openScripted(page, 'playing');
  const timeline = page.getByRole('slider', { name: /^Timeline/ });
  const box = await timeline.boundingBox();
  if (!box) throw new Error('the timeline is not visible');
  await page.mouse.click(box.x + box.width * 0.4, box.y + box.height / 2);
  await expect(page.getByRole('group', { name: /^Go back .* with which settings/ })).toBeVisible();
  await page.keyboard.press('Escape');

  await timeline.focus();
  await page.keyboard.press('PageDown');
  await expect(timeline).toHaveAttribute('aria-valuetext', /^1 min ago, \S+/);
  await page.keyboard.press('Enter');
  // Nothing was changed in the last minute, so nothing is asked.
  await expect(status(page)).toHaveText('Fading to 1 min back.');
});

test('a stretch is saved as heard, unless a finished piece is asked for', async ({ page }) => {
  await openScripted(page, 'playing');
  await page.getByRole('button', { name: 'Save a stretch' }).click();
  await expect(page.getByRole('radio', { name: 'As heard' })).toBeChecked();
  await page.getByRole('radio', { name: 'As a finished piece' }).check();
  await page.getByRole('slider', { name: 'Stretch to save, lowest' }).focus();
  await page.keyboard.press('ArrowRight');
  await page.getByRole('button', { name: 'MIDI' }).click();

  await expect(status(page)).toHaveText(/^Exporting 4 min 59 s as MIDI\.$/);
  await expect(status(page)).toHaveText(/^Saved soundscape-\S+\.mid, 4 min 59 s\.$/);
});

test('a replay file is offered beside a stretch, for the whole timeline', async ({ page }) => {
  await openScripted(page, 'playing');
  await page.getByRole('button', { name: 'Save a stretch' }).click();
  await page.getByRole('button', { name: 'Replay file The whole timeline' }).click();
  await expect(status(page)).toHaveText(/^Saved soundscape-\S+\.json, for the whole timeline\.$/);
});

for (const [room, viewport] of Object.entries(SIZES)) {
  test(`the ends of the stretch stay in view above the panel on a ${room} page`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await openScripted(page, 'playing');
    await page.getByRole('button', { name: 'Save a stretch' }).click();
    const panel = page.getByRole('group', { name: /^Save/ });
    await expect(panel).toBeInViewport({ ratio: 1 });
    const top = (await panel.boundingBox())?.y ?? 0;
    const ends = await page.getByRole('slider', { name: /^Stretch to save/ }).all();
    expect(ends).toHaveLength(2);
    for (const end of ends) {
      const box = await end.boundingBox();
      expect(box && box.y + box.height).toBeLessThanOrEqual(top);
    }
  });
}

test('the browser asks before a recording is lost with the page', async ({ page }) => {
  let questions = 0;
  page.on('dialog', (dialog) => {
    if (dialog.type() === 'beforeunload') questions++;
    void dialog.accept();
  });
  await openScripted(page, 'playing');
  const record = page.getByRole('button', { name: /^Record/ });
  const stop = page.getByRole('button', { name: /^Stop/ });
  await record.click();
  await expect(stop).toBeVisible();
  await page.reload();
  expect(questions).toBe(1);

  await record.click();
  await stop.click();
  await page.getByRole('button', { name: 'Download' }).click();
  await expect(status(page)).toHaveText('Did the file arrive?');
  await page.reload();
  expect(questions).toBe(2);

  await record.click();
  await stop.click();
  await page.getByRole('button', { name: 'Discard' }).click();
  await page.reload();
  expect(questions).toBe(2);
});

test('a stretch that is being saved can be cancelled in the same place', async ({ page }) => {
  await openScripted(page, 'playing');
  const button = page.getByRole('button', { name: 'Save a stretch' });
  const place = await button.boundingBox();
  await button.click();
  await page.getByRole('button', { name: 'Audio' }).click();
  const cancel = page.getByRole('button', { name: /^Cancel, \d+%$/ });
  await expect(cancel).toBeVisible();
  expect(await cancel.boundingBox()).toEqual(place);
  await cancel.click();

  await expect(status(page)).toHaveText('Nothing was saved.');
  await expect(button).toBeEnabled();
});

test('a drag over the timeline selects a stretch', async ({ page }) => {
  await openScripted(page, 'playing');
  const box = await page.getByRole('slider', { name: /^Timeline/ }).boundingBox();
  if (!box) throw new Error('the timeline is not visible');
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width * 0.7, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.4, y, { steps: 5 });
  await page.mouse.up();

  await expect(page.getByRole('group', { name: /^Save \d+ min/ })).toBeVisible();
});

test('recording runs until it is stopped, and can be thrown away', async ({ page }) => {
  await openScripted(page, 'recording');
  await page.getByRole('button', { name: /^Stop/ }).click();
  await expect(status(page)).toHaveText(/^Recorded \d+ s\.$/);
  await page.getByRole('button', { name: 'Discard' }).click();

  await expect(status(page)).toHaveText('Recording discarded.');
  await expect(page.getByRole('button', { name: 'Record' })).toBeFocused();
});

test('after a failure the page offers ways to go on', async ({ page }) => {
  await openScripted(page, 'failed');
  const failure = page.getByRole('group', { name: 'The sound has stopped working' });
  await expect(failure.getByRole('button', { name: /^Reload/ })).toBeFocused();
  await expect(failure.getByRole('button', { name: /^Start a new piece/ })).toBeEnabled();
  const report = failure.getByRole('button', { name: /^Save a report/ });
  const place = await report.boundingBox();
  await report.click();
  await expect(report).toContainText('Look for soundscape-2026-01-05-0907.json in your downloads.');
  expect(await report.boundingBox()).toEqual(place);

  await openScripted(page, 'unreadable');
  await expect(report).toBeDisabled();
  await expect(report).toContainText('Not possible: the timeline could not be read.');
  await expect(failure.getByRole('button', { name: /^Start a new piece/ })).toBeEnabled();
});

test('less of that can be undone', async ({ page }) => {
  await openScripted(page, 'playing');
  await page.getByRole('button', { name: 'Less of that' }).click();
  await expect(status(page)).toHaveText(/^Turned the .* down\.$/);
  await page.getByRole('button', { name: 'Undo' }).click();

  await expect(status(page)).toHaveText(/back as before\.$/);
});

test('a key that was picked shows as on its way until the harmony gets there', async ({ page }) => {
  await openScripted(page, 'more');
  await page.getByRole('combobox', { name: 'Key' }).selectOption('G');

  await expect(page.getByText('On its way from D')).toBeVisible();
});

test('the noise can be turned off', async ({ page }) => {
  await openScripted(page, 'playing');
  const noise = page.locator('.setting-box', { hasText: 'Noise' });
  await noise.getByRole('slider').focus();
  await page.keyboard.press('Home');

  await expect(noise.locator('.value')).toHaveText('off');
  await expect(page.locator('.sentence')).toContainText('no added noise');
});

test('a range that is pushed shut still has two ends', async ({ page }) => {
  await openScripted(page, 'more');
  const lowest = page.getByRole('slider', { name: 'Bells level, lowest' });
  await lowest.focus();
  await page.keyboard.press('End');

  await expect(lowest).toBeFocused();
  await expect(page.getByRole('slider', { name: 'Bells level, highest' })).toHaveValue('0.7');
  await page.getByRole('checkbox', { name: 'Bells wanders within a range' }).uncheck();
  await expect(page.getByRole('slider', { name: 'Bells level', exact: true })).toHaveValue('0.7');
});

test('a scene of the listener survives a reload', async ({ page }) => {
  await openScripted(page, 'playing');
  await page.getByRole('button', { name: 'Your scenes' }).click();
  await page.getByRole('textbox').fill('Rain');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await page.reload();
  await page.getByRole('button', { name: 'Your scenes' }).click();

  await expect(page.getByRole('button', { name: 'Rain', exact: true })).toBeVisible();
});

test('a scene is copied as a link and imported from it', async ({ page, browserName }) => {
  await allowClipboard(page, browserName);
  await openScripted(page, 'playing');
  const tempo = page.getByRole('slider', { name: 'Tempo' });
  await tempo.fill('90');
  await page.getByRole('button', { name: 'Your scenes' }).click();
  const sheet = page.getByRole('group', { name: 'Your scenes' });
  const note = sheet.getByRole('status');
  await sheet.getByRole('button', { name: 'Copy as a link' }).press('Enter');
  await expect(note).toHaveText('Link copied.');
  const link = await readClipboard(page);
  expect(link).toMatch(/^https:\/\/macourteau\.github\.io\/soundscape\/#[\w-]{50}$/);

  await page.keyboard.press('Escape');
  await tempo.fill('50');
  await writeClipboard(page, ` ${link}\n`);
  await page.getByRole('button', { name: 'Your scenes' }).click();
  await sheet.getByRole('button', { name: 'Import from clipboard' }).press('Enter');
  await expect(note).toHaveText('Scene imported.');
  await expect(tempo).toHaveValue('90');
  await expect(status(page)).toHaveText('Crossfading to the shared scene.');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(tempo).toHaveValue('50');
});

test('says so when the clipboard is of no use', async ({ page, browserName }) => {
  await allowClipboard(page, browserName);
  await openScripted(page, 'playing');
  await page.getByRole('button', { name: 'Your scenes' }).click();
  const sheet = page.getByRole('group', { name: 'Your scenes' });
  const note = sheet.getByRole('status');
  const copy = sheet.getByRole('button', { name: 'Copy as a link' });
  const paste = sheet.getByRole('button', { name: 'Import from clipboard' });
  await writeClipboard(page, 'https://macourteau.github.io/soundscape/#BAAA');
  await paste.click();
  await expect(note).toHaveText('There is no scene in the clipboard.');

  for (const clipboard of ['refused', 'missing']) {
    await page.evaluate((isMissing) => {
      const refuse = () => Promise.reject(new Error('not allowed'));
      const value = isMissing ? undefined : { readText: refuse, writeText: refuse };
      Object.defineProperty(Navigator.prototype, 'clipboard', { value, configurable: true });
    }, clipboard === 'missing');
    await copy.click();
    await expect(note, clipboard).toHaveText('The browser did not allow copying.');
    await paste.click();
    await expect(note, clipboard).toHaveText('The browser did not allow reading the clipboard.');
  }
  await expect(status(page)).toHaveCount(0);
});

test('every slider can be moved with the arrow keys', async ({ page }) => {
  await openScripted(page, 'more');
  for (const slider of await usableSliders(page)) {
    const before = await slider.inputValue();
    await slider.focus();
    await page.keyboard.press('ArrowRight');
    if ((await slider.inputValue()) === before) await page.keyboard.press('ArrowLeft');
    expect(await slider.inputValue(), String(await slider.getAttribute('aria-label'))).not.toBe(before);
  }
});

for (const [room, viewport] of Object.entries(SIZES)) {
  for (const theme of ['light', 'dark'] as const) {
    test(`every state is sound on a ${room} ${theme} page`, async ({ page }) => {
      const problems: string[] = [];
      page.on('pageerror', ({ message }) => problems.push(message));
      page.on('console', (message) => {
        if (['error', 'warning'].includes(message.type())) problems.push(message.text());
      });
      page.on('request', (request) => {
        const url = request.url();
        if (!url.startsWith(new URL(SCRIPTED_PAGE).origin) && !url.startsWith('data:')) {
          problems.push(url);
        }
      });
      await page.setViewportSize(viewport);
      await page.emulateMedia({ colorScheme: theme });
      for (const state of STATES) {
        await openScripted(page, state);
        const found = await page.evaluate(() => {
          const controls = [...document.querySelectorAll('button, input, select')];
          const nameless = controls.filter((control) => {
            const labels = control instanceof HTMLInputElement ? (control.labels?.length ?? 0) : 0;
            const isShown = control.checkVisibility({ visibilityProperty: true });
            return isShown && !control.ariaLabel && !control.textContent && !labels;
          });
          return {
            overflow: document.documentElement.scrollWidth - innerWidth,
            nameless: nameless.map(({ outerHTML }) => outerHTML),
          };
        });
        expect(found, state).toEqual({ overflow: 0, nameless: [] });
      }
      expect(problems).toEqual([]);
    });
  }
}
