import { allowClipboard, writeClipboard } from './clipboard';
import { type Frame, openScripted, pressControls, SIZES } from './scripted';
import { expect, ONE_BROWSER, type Page, test } from './test';

/**
 * Nothing on the page moves because something else changed: the rule of
 * `docs/ux-design.md`.
 */

type Places = Record<string, [left: number, top: number, width: number]>;

declare global {
  interface Window {
    places: () => Places;
    moved: (before: Places) => string[];
    movedDuring: (before: Places, frames: number) => Promise<string[]>;
  }
}

/** Runs in the page: tells where everything is. */
function keepLooking(): void {
  // Tells texts apart that are the same, such as two instruments that are off.
  const numbers = new Map<Element, number>();

  /** Where every control and every text is. Texts that change are no longer the same text. */
  window.places = () => {
    const found: Places = {};
    const counts: Record<string, number> = {};
    const isFixed = (element: Element | null): boolean =>
      element !== null &&
      (getComputedStyle(element).position === 'fixed' || isFixed(element.parentElement));
    const add = (element: Element, kind: string) => {
      const isVisible = element.checkVisibility({
        opacityProperty: true,
        visibilityProperty: true,
      });
      const { left, top, width, height } = element.getBoundingClientRect();
      if (!isVisible || !width || !height) return;
      counts[kind] = (counts[kind] ?? 0) + 1;
      const name = `${kind} #${counts[kind]}`;
      found[name] = [left + scrollX, top + (isFixed(element) ? 0 : scrollY), width];
    };
    for (const control of document.querySelectorAll('button, select, canvas, .slider, .check')) {
      const input = control.querySelector('input');
      const name = control.ariaLabel ?? input?.ariaLabel ?? control.textContent;
      add(control, `${control.tagName} ${name.replace(/\d+/g, '#')}`);
    }
    const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) {
      const text = texts.currentNode.textContent?.trim() ?? '';
      const element = texts.currentNode.parentElement;
      // The tip over the timeline is meant to follow the pointer.
      if (/[a-z]{2}/i.test(text) && element && !element.closest('button, option, .tip')) {
        numbers.set(element, numbers.get(element) ?? numbers.size);
        add(element, `text ${numbers.get(element)} ${text}`);
      }
    }
    return found;
  };

  /** What is somewhere else than before, by more than a pixel. */
  window.moved = (before) => {
    const after = window.places();
    return Object.entries(before).flatMap(([name, place]) => {
      const now = after[name];
      if (!now || place.every((value, index) => Math.abs(value - (now[index] ?? 0)) <= 1))
        return [];
      return [`${name}: ${place.join()} -> ${now.join()}`];
    });
  };

  /** What is somewhere else in any of the next frames. */
  window.movedDuring = async (before, frames) => {
    const found = new Set<string>();
    for (let frame = 0; frame < frames; frame++) {
      await new Promise(requestAnimationFrame);
      for (const what of window.moved(before)) found.add(what);
    }
    return [...found];
  };
}

/** Where everything is. There is much to see in every state. */
async function places(page: Page): Promise<Places> {
  const found = await page.evaluate(() => window.places());
  expect(Object.keys(found).length).toBeGreaterThan(40);
  return found;
}

/** Expects that everything stays where it was, also while something fades in or out. */
async function expectStill(page: Page, before: Places, when: string): Promise<void> {
  const moved = await page.evaluate((before) => window.movedDuring(before, 12), before);
  expect(moved, when).toEqual([]);
}

/** Where the first name is. */
const leftOf = (frame: Frame | undefined) => frame?.names[0]?.left ?? NaN;

const status = (page: Page) => page.locator('.slot:not(.away) > span');

test.beforeEach(async ({ page }) => {
  await page.addInitScript(keepLooking);
});

for (const [room, viewport] of Object.entries(SIZES)) {
  test.describe(`on a ${room} page`, ONE_BROWSER, () => {
    test.use({ viewport });

    test('no value of any slider moves anything', async ({ page }) => {
      await openScripted(page, 'more');
      const before = await places(page);
      expect(Object.keys(before).filter((name) => name.startsWith('SPAN')).length).toBeGreaterThan(
        12,
      );
      const [sliders, problems] = await page.evaluate(async (before) => {
        const problems = new Set<string>();
        const inputs = document.querySelectorAll<HTMLInputElement>('input[type=range]');
        const sliders = [...inputs].filter((input) => !input.closest('[inert]'));
        for (const slider of sliders) {
          const { min, max, ariaLabel } = slider;
          slider.focus();
          for (let tenth = 0; tenth <= 10; tenth++) {
            slider.valueAsNumber = Number(min) + ((Number(max) - Number(min)) * tenth) / 10;
            slider.dispatchEvent(new Event('input', { bubbles: true }));
            await new Promise((resolve) => setTimeout(resolve));
            for (const what of window.moved(before)) {
              problems.add(`${ariaLabel} at ${tenth}0%: ${what}`);
            }
          }
          if (document.activeElement !== slider) problems.add(`${ariaLabel} has lost the focus`);
        }
        return [sliders.length, [...problems]];
      }, before);

      // Eight levels, of which some have two ends, and the settings of the whole sound.
      expect(sliders).toBeGreaterThanOrEqual(20);
      expect(problems).toEqual([]);
      // The session answers a little late.
      await expectStill(page, before, 'after all of them');
    });

    test('no message moves anything', async ({ page }) => {
      await openScripted(page, 'playing');
      const before = await places(page);
      for (const [name, message] of [
        ['Stay like this', /^Holding near this harmony/],
        ['Move on', /^Moving to a different harmony/],
        ['Less of that', /^Turned the .* down\.$/],
        ['Record', 'Recording what you hear.'],
        ['Still', 'Crossfading to Still.'],
      ] as const) {
        await page.getByRole('button', { name, exact: true }).click();
        await expect(status(page).filter({ hasText: message })).toBeVisible();
        await expectStill(page, before, `after ${name}`);
      }

      await openScripted(page, 'stopped');
      await expect(status(page)).toHaveText(/^The audio device stopped the sound\./);
      const stopped = await places(page);
      await page.getByRole('button', { name: 'Play', exact: true }).click();
      await expect(status(page)).toHaveCount(0);
      await expectStill(page, stopped, 'when the sound goes on');
    });

    test('nothing in the sheet of scenes moves anything', async ({ page, browserName }) => {
      await allowClipboard(page, browserName);
      await openScripted(page, 'playing');
      await page.getByRole('button', { name: 'Your scenes' }).click();
      const note = page.locator('.sheet .note');
      // In Chromium the tests before this one leave theirs.
      await writeClipboard(page, 'something else');
      // While the sheet is fading in, it does not count as visible yet.
      await expect.poll(() => places(page)).toHaveProperty(['BUTTON Copy as a link #1']);
      const before = await places(page);
      for (const [name, message] of [
        ['Import from clipboard', 'There is no scene in the clipboard.'],
        ['Copy as a link', 'Link copied.'],
        ['Import from clipboard', 'Scene imported.'],
      ] as const) {
        await page.getByRole('button', { name }).click();
        await expect(note).toHaveText(message);
        await expectStill(page, before, message);
      }
    });

    test('saving a stretch and ending a recording move nothing', async ({ page }) => {
      await page.clock.install();
      await openScripted(page, 'recording');
      const before = await places(page);
      await page.getByRole('button', { name: 'Save a stretch' }).click();
      await page.getByRole('button', { name: 'Audio' }).click();
      await expect(page.getByRole('button', { name: /^Cancel, \d+%$/ })).toBeVisible();
      await page.getByRole('button', { name: /^Stop/ }).click();
      await expectStill(page, before, 'while it is saved');
      // As long as the export takes, and then as long as its message stays.
      await page.clock.runFor(2000);
      await expect(page.getByText(/^Saved soundscape/)).toBeVisible();
      await expectStill(page, before, 'once it is saved');
      await page.clock.runFor(7000);
      await expect(page.getByText(/^Recorded/)).toBeVisible();
      await expectStill(page, before, 'when the recording is offered again');
      await page.getByRole('button', { name: 'Download' }).click();
      await expect(page.getByText('Did the file arrive?')).toBeVisible();
      await expectStill(page, before, 'once it was downloaded');
      await page.getByRole('button', { name: 'Discard' }).click();
      await expect(page.getByText('Recording discarded.')).toBeVisible();
      await expectStill(page, before, 'after that');
    });

    test('no question moves anything', async ({ page }) => {
      await openScripted(page, 'playing');
      const before = await places(page);
      const question = page.getByRole('group', { name: /^(Go back|Save) 5 min/ });
      for (const name of ['Back 5 minutes', 'Save a stretch']) {
        await page.getByRole('button', { name }).click();
        await expect(question).toBeVisible();
        await expectStill(page, before, name);
        await page.keyboard.press('Escape');
        await expect(question).toBeHidden();
        await expectStill(page, before, `after ${name}`);
      }
    });

    test('opening the controls, and closing them midway, moves names sideways only', async ({
      page,
    }) => {
      await openScripted(page, 'playing');
      // The first press opens the controls. Of the next two, one stops the other midway.
      const [opened, turned] = [await pressControls(page, 1), await pressControls(page, 2)];
      const first = opened[0];
      expect(first?.names).toHaveLength(8);
      for (const { height, names } of [...opened, ...turned]) {
        expect(height).toBe(first?.height);
        expect(names.map(({ top }) => top)).toEqual(first?.names.map(({ top }) => top));
        expect(names.every(({ isThere }) => isThere)).toBe(true);
      }
      const width = Math.abs(leftOf(opened.at(-1)) - leftOf(first));
      expect(width).toBeGreaterThan(100);
      // Those two turned round on the way, and led back to where they began.
      const lefts = turned.map(leftOf);
      const span = Math.max(...lefts) - Math.min(...lefts);
      expect(span).toBeGreaterThan(20);
      expect(span).toBeLessThan(width);
      expect(lefts.at(-1)).toBeCloseTo(leftOf(turned[0]), 0);
    });
  });
}

test('only the pointer moves a slider that it holds', async ({ page }) => {
  await openScripted(page, 'playing');
  const slider = page.locator('.slider', { has: page.getByLabel('Tempo') });
  await slider.scrollIntoViewIfNeeded();
  const box = await slider.boundingBox();
  if (!box) throw new Error('the slider is not visible');
  const y = box.y + box.height / 2;
  const value = () =>
    page.getByLabel('Tempo').evaluate((input: HTMLInputElement) => input.valueAsNumber);

  await page.mouse.move(box.x + 18, y);
  await page.mouse.down();
  const values: number[] = [];
  for (let step = 0; step <= 10; step++) {
    await page.mouse.move(box.x + 18 + ((box.width - 36) * step) / 10, y);
    const now = await value();
    // The session answers in between, a little late.
    await page.waitForTimeout(40);
    expect(await value()).toBe(now);
    values.push(now);
  }
  expect(values).toEqual(values.toSorted((a, b) => a - b));
  expect(values[0]).toBeLessThan(35);
  expect(values.at(-1)).toBeGreaterThan(115);

  // A scene has a tempo of its own, which shows once the slider is free.
  await page.getByRole('button', { name: 'Still', exact: true }).press('Enter');
  await expect(page.locator('.tempo .value')).toHaveText('52 beats a minute');
  expect(await value()).toBe(values.at(-1));
  await page.mouse.up();
  await expect.poll(value).toBe(52);
  expect(await slider.boundingBox()).toEqual(box);
});
