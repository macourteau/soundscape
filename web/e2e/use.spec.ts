import type { Locator } from '@playwright/test';

import { SCRIPTED_PAGE } from '../playwright.config';
import { allowClipboard, readClipboard, writeClipboard } from './clipboard';
import { openScripted, SIZES, usableSliders, waitForStillness } from './scripted';
import { expect, ONE_BROWSER, type Page, test } from './test';

const STATES = [
  ...['first', 'playing', 'more', 'ask', 'returned', 'recording'],
  ...['stopped', 'failed', 'unreadable'],
];

/** Milliseconds that an export takes on the scripted page, and some more. */
const EXPORT = 2000;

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

test('a seek asks about the settings, and does what is chosen', async ({ page }) => {
  await page.clock.install();
  await openScripted(page, 'playing');
  const back = page.getByRole('button', { name: 'Back 5 minutes' });
  const question = page.getByRole('group', { name: 'Go back 5 min with which settings?' });
  for (const [choice, message] of [
    ['Replay my changes', 'Fading to 5 min back.'],
    ['Keep current settings', 'Fading to 5 min back, with your current settings.'],
    ['Go back to the settings from then', 'Fading to 5 min back, with the settings from then.'],
  ] as const) {
    // Safari gives no focus to a button that is clicked.
    await back.press('Enter');
    await expect(question).toContainText('Since then you changed noise.');
    await expect(question.getByRole('button', { name: 'Replay my changes' })).toBeFocused();
    await question.getByRole('button', { name: choice }).click();

    await expect(question).toBeHidden();
    await expect(status(page)).toHaveText(message);
    await expect(back).toBeFocused();
    await page.getByRole('button', { name: 'Return to where I was' }).click();
    await expect(status(page)).toHaveText('Back where you were.');
    // The page says so up to a heartbeat before it knows again what was changed on the way there.
    await page.clock.runFor(500);
  }
});

test('after a seek in a hidden tab the choices speak of before', ONE_BROWSER, async ({ page }) => {
  await openScripted(page, 'returned');
  const offer = page.getByRole('group', { name: 'You went back 10 min while away' });
  await expect(offer.getByRole('button', { name: 'Keep the settings from before' })).toBeVisible();
  await offer.getByRole('button', { name: 'Return to where I was' }).click();

  await expect(offer).toBeHidden();
  await expect(status(page)).toHaveText('Back where you were.');
});

test('a click on the timeline goes there, keys do too, and a drag selects a stretch', async ({
  page,
}) => {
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

  await page.mouse.move(box.x + box.width * 0.7, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.4, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
  await expect(page.getByRole('group', { name: /^Save \d+ min/ })).toBeVisible();
});

test(
  'a stretch is saved as heard, unless a finished piece is asked for',
  ONE_BROWSER,
  async ({ page }) => {
    await page.clock.install();
    await openScripted(page, 'playing');
    const button = page.getByRole('button', { name: 'Save a stretch' });
    const place = await button.boundingBox();
    await button.click();
    await expect(page.getByRole('radio', { name: 'As heard' })).toBeChecked();
    await page.getByRole('radio', { name: 'As a finished piece' }).check();
    await page.getByRole('slider', { name: 'Stretch to save, lowest' }).focus();
    await page.keyboard.press('ArrowRight');
    await page.getByRole('button', { name: 'MIDI' }).click();
    await expect(status(page)).toHaveText(/^Exporting 4 min 59 s as MIDI\.$/);
    await page.clock.runFor(EXPORT);
    await expect(status(page)).toHaveText(/^Saved soundscape-\S+\.mid, 4 min 59 s\.$/);

    // It can be cancelled in the same place.
    await button.click();
    await page.getByRole('button', { name: 'Audio' }).click();
    const cancel = page.getByRole('button', { name: /^Cancel, \d+%$/ });
    await expect(cancel).toBeVisible();
    expect(await cancel.boundingBox()).toEqual(place);
    await cancel.click();
    await page.clock.runFor(EXPORT);
    await expect(status(page)).toHaveText('Nothing was saved.');
    await expect(button).toBeEnabled();

    // A replay file is offered beside it, for the whole timeline.
    await button.click();
    await page.getByRole('button', { name: 'Replay file The whole timeline' }).click();
    await expect(status(page)).toHaveText(/^Saved soundscape-\S+\.json, for the whole timeline\.$/);
  },
);

test('a page that has only just begun has too little to save', ONE_BROWSER, async ({ page }) => {
  await openScripted(page, 'first');
  // Both at once, before anything has been heard.
  await page.evaluate(async () => {
    const button = (name: string) =>
      [...document.querySelectorAll('button')].find(
        (button) => (button.ariaLabel ?? button.textContent) === name,
      );
    button('Play')?.click();
    while (button('Save a stretch')?.disabled) await new Promise((resolve) => setTimeout(resolve));
    button('Save a stretch')?.click();
  });
  await expect(status(page)).toHaveText('There is too little to save yet.');
  await expect(page.getByRole('button', { name: 'Save a stretch' })).toBeEnabled();
});

test('the ends of the stretch stay in view above the panel', async ({ page }) => {
  await openScripted(page, 'playing');
  await page.getByRole('button', { name: 'Save a stretch' }).click();
  const panel = page.getByRole('group', { name: /^Save/ });
  const ends = page.getByRole('slider', { name: /^Stretch to save/ });
  await expect(ends).toHaveCount(2);
  for (const [room, viewport] of Object.entries(SIZES)) {
    await page.setViewportSize(viewport);
    await waitForStillness(page);
    await expect(panel, room).toBeInViewport({ ratio: 1 });
    const top = (await panel.boundingBox())?.y ?? 0;
    for (const end of await ends.all()) {
      const box = await end.boundingBox();
      expect(box && box.y + box.height, room).toBeLessThanOrEqual(top);
    }
  }
});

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

  // What the browser goes by when it decides whether to ask.
  const wouldAsk = () =>
    page.evaluate(() => !window.dispatchEvent(new Event('beforeunload', { cancelable: true })));
  expect(await wouldAsk()).toBe(false);
  await record.click();
  await stop.click();
  await expect(status(page)).toHaveText(/^Recorded \d+ s\.$/);
  await page.getByRole('button', { name: 'Download' }).click();
  await expect(status(page)).toHaveText('Did the file arrive?');
  expect(await wouldAsk()).toBe(true);
  await page.getByRole('button', { name: 'Discard' }).click();
  await expect(status(page)).toHaveText('Recording discarded.');
  await expect(record).toBeFocused();
  expect(await wouldAsk()).toBe(false);
});

test('after a failure the page offers ways to go on', ONE_BROWSER, async ({ page }) => {
  await openScripted(page, 'failed');
  const failure = page.getByRole('group', { name: 'The sound has stopped working' });
  await expect(failure.getByRole('button', { name: /^Reload/ })).toBeFocused();
  await expect(failure.getByRole('button', { name: /^Start a new piece/ })).toBeEnabled();
  const report = failure.getByRole('button', { name: /^Save a report/ });
  const place = await report.boundingBox();
  await report.click();
  await expect(report).toContainText('Look for soundscape-2026-01-05-0907.json in your downloads.');
  expect(await report.boundingBox()).toEqual(place);
});

test('what is set shows in words at once, or as on its way', ONE_BROWSER, async ({ page }) => {
  await openScripted(page, 'more');
  const noise = page.locator('.setting-box', { hasText: 'Noise' });
  await noise.getByRole('slider').press('Home');
  await expect(noise.locator('.value')).toHaveText('off');
  await expect(page.locator('.sentence')).toContainText('no added noise');

  await page.getByRole('combobox', { name: 'Key' }).selectOption('G');
  await expect(page.getByText('On its way from D')).toBeVisible();
});

test('a range that is pushed shut still has two ends', ONE_BROWSER, async ({ page }) => {
  await openScripted(page, 'more');
  const lowest = page.getByRole('slider', { name: 'Bells level, lowest' });
  await lowest.focus();
  await page.keyboard.press('End');

  await expect(lowest).toBeFocused();
  await expect(page.getByRole('slider', { name: 'Bells level, highest' })).toHaveValue('0.7');
  await page.getByRole('checkbox', { name: 'Bells wanders within a range' }).uncheck();
  await expect(page.getByRole('slider', { name: 'Bells level', exact: true })).toHaveValue('0.7');
});

test('a range grows only between its ends', ONE_BROWSER, async ({ page }) => {
  await openScripted(page, 'more');
  const lowest = page.getByRole('slider', { name: 'Bells level, lowest' });
  const outline = page.locator('.slider', { has: lowest }).locator('.setting');
  const width = async (part: Locator) => (await part.boundingBox())?.width ?? 0;
  const ends = outline.locator('.end path');
  const before = [await width(outline), await width(ends.first()), await width(ends.last())];
  await lowest.press('Home');

  expect(await width(outline)).toBeGreaterThan((before[0] ?? 0) + 20);
  expect(await width(ends.first())).toBeCloseTo(before[1] ?? 0, 1);
  expect(await width(ends.last())).toBeCloseTo(before[2] ?? 0, 1);
});

test('the name of a scene can be typed as soon as the sheet is open', async ({ page }) => {
  await openScripted(page, 'playing');
  const selected = await page
    .getByRole('button', { name: 'Your scenes' })
    .evaluate((button: HTMLElement) => {
      button.click();
      const field = document.activeElement as HTMLInputElement;
      return field.value.slice(field.selectionStart ?? 0, field.selectionEnd ?? 0);
    });
  expect(selected).toBe('My scene 1');
  await page.keyboard.type('Rain');

  await expect(page.getByRole('textbox')).toHaveValue('Rain');
});

test('an open sheet leaves the focus where the listener moves it', async ({ page }) => {
  await openScripted(page, 'playing');
  const copy = page.getByRole('button', { name: 'Copy as a link', includeHidden: true });
  await copy.evaluate(async (copy) => {
    const sheet = copy.closest<HTMLElement>('[popover]');
    // The browser tells the page a little after the sheet has opened.
    const told = new Promise((resolve) => {
      sheet?.addEventListener('toggle', resolve, { once: true });
    });
    document.querySelector<HTMLElement>(`[popovertarget="${sheet?.id}"]`)?.click();
    copy.focus();
    await told;
    await new Promise(requestAnimationFrame);
  });

  await expect(copy).toBeFocused();
});

test('a scene of the listener survives a reload', ONE_BROWSER, async ({ page }) => {
  await openScripted(page, 'playing');
  await page.getByRole('button', { name: 'Your scenes' }).click();
  await page.getByRole('textbox').fill('Rain');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await page.reload();
  await page.getByRole('button', { name: 'Your scenes' }).click();

  await expect(page.getByRole('button', { name: 'Rain', exact: true })).toBeVisible();
});

test(
  'a scene is copied as a link and imported from it',
  ONE_BROWSER,
  async ({ page, browserName }) => {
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
    expect(link).toMatch(/^https:\/\/macourteau\.github\.io\/soundscape\/#[\w-]{50,56}$/);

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
  },
);

test('says so when the clipboard is of no use', ONE_BROWSER, async ({ page, browserName }) => {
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
  const sliders = await usableSliders(page);
  const values = () => Promise.all(sliders.map((slider) => slider.inputValue()));
  const before = await values();
  for (const slider of sliders) await slider.press('ArrowRight');
  const after = await values();
  for (const [index, slider] of sliders.entries()) {
    if (after[index] !== before[index]) continue;
    // This one was at its end.
    await slider.press('ArrowLeft');
    const name = String(await slider.getAttribute('aria-label'));
    expect(await slider.inputValue(), name).not.toBe(before[index]);
  }
});

test('every instrument is named in full', async ({ page }) => {
  test.skip(process.platform !== 'darwin', 'Linux has none of the fonts that the page asks for');
  await openScripted(page, 'more');
  for (const [room, viewport] of Object.entries(SIZES)) {
    await page.setViewportSize(viewport);
    const tooNarrow = await page.evaluate(() => {
      const lists = [...document.querySelectorAll<HTMLElement>('select.instrument')];
      const isTooNarrow = (list: HTMLElement) => {
        const { width } = list.getBoundingClientRect();
        // As wide as its longest name.
        list.style.width = 'max-content';
        const needed = list.getBoundingClientRect().width;
        list.style.width = '';
        return needed > width;
      };
      return lists.filter(isTooNarrow).map(({ ariaLabel }) => ariaLabel);
    });
    expect(tooNarrow, room).toEqual([]);
  }
});

test('every state is sound on every page', async ({ page }) => {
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
  for (const state of STATES) {
    await openScripted(page, state);
    for (const [room, viewport] of Object.entries(SIZES)) {
      await page.setViewportSize(viewport);
      await waitForStillness(page);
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
      expect(found, `${state} on a ${room} page`).toEqual({ overflow: 0, nameless: [] });
    }
  }
  expect(problems).toEqual([]);
});

/** Every text that is hard to read: its contrast with the ground is less than WCAG 2 asks for. */
function paleTexts(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const context = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
    if (!context) throw new Error('there is no canvas');
    const paint = (colour: string, opacity = 1) => {
      context.globalAlpha = opacity;
      context.fillStyle = colour;
      context.fillRect(0, 0, 1, 1);
    };
    const luminance = () => {
      const linear = [...context.getImageData(0, 0, 1, 1).data].map((byte) => {
        const part = byte / 255;
        return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
      });
      const [red = 0, green = 0, blue = 0] = linear;
      return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    };
    const pale: string[] = [];
    let seen = 0;
    const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) {
      const text = texts.currentNode.textContent?.trim();
      const element = texts.currentNode.parentElement;
      if (!text || !element) continue;
      const isShown = element.checkVisibility({ opacityProperty: true, visibilityProperty: true });
      // What cannot be used may be pale.
      if (!isShown || element.closest('[inert], :disabled, .hidden, option')) continue;
      seen++;
      const around: Element[] = [];
      for (let next: Element | null = element; next; next = next.parentElement)
        around.unshift(next);
      for (const each of around) paint(getComputedStyle(each).backgroundColor);
      const ground = luminance();
      const { color, fontSize, fontWeight } = getComputedStyle(element);
      paint(
        color,
        around.reduce((all, each) => all * Number(getComputedStyle(each).opacity), 1),
      );
      const [dark = 0, light = 0] = [ground, luminance()].sort((a, b) => a - b);
      const size = Number.parseFloat(fontSize);
      const isLarge = size >= 24 || (size >= 18.66 && Number(fontWeight) >= 700);
      const contrast = (light + 0.05) / (dark + 0.05);
      if (contrast < (isLarge ? 3 : 4.5)) pale.push(`${text}: ${contrast.toFixed(2)}`);
    }
    if (seen < 5) pale.push(`only ${seen} texts were found`);
    return pale;
  });
}

for (const theme of ['light', 'dark'] as const) {
  test(`every text can be read on a ${theme} page`, ONE_BROWSER, async ({ page }) => {
    await page.emulateMedia({ colorScheme: theme });
    const shown = theme === 'dark' ? 'night' : 'day';
    for (const state of STATES) {
      await openScripted(page, state);
      await expect(page.locator('html')).toHaveAttribute('data-page', shown);
      // What fades in is pale at first.
      await expect.poll(() => paleTexts(page), { message: state }).toEqual([]);
    }
  });
}
