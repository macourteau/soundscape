import { allowClipboard, writeClipboard } from './clipboard';
import { openScripted, SIZES, usableSliders, waitForStillness } from './scripted';
import { expect, type Page, test } from './test';

/**
 * Nothing on the page moves because something else changed: the rule of
 * `docs/ux-design.md`.
 */

type Places = Record<string, [left: number, top: number, width: number]>;

declare global {
  interface Window {
    /** Tells texts apart that are the same, such as two instruments that are off. */
    numbers?: Map<Element, number>;
  }
}

/** Where every control and every text is. Texts that change are no longer the same text. */
function places(page: Page): Promise<Places> {
  return page.evaluate(() => {
    const found: Places = {};
    const counts: Record<string, number> = {};
    const isFixed = (element: Element | null): boolean =>
      element !== null &&
      (getComputedStyle(element).position === 'fixed' || isFixed(element.parentElement));
    const add = (element: Element, kind: string) => {
      const isVisible = element.checkVisibility({ opacityProperty: true, visibilityProperty: true });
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
        const numbers = (window.numbers ??= new Map());
        numbers.set(element, numbers.get(element) ?? numbers.size);
        add(element, `text ${numbers.get(element)} ${text}`);
      }
    }
    return found;
  });
}

/** What is somewhere else than before, by more than a pixel. */
function moved(before: Places, after: Places): string[] {
  return Object.entries(before).flatMap(([name, place]) => {
    const now = after[name];
    if (!now || place.every((value, index) => Math.abs(value - (now[index] ?? 0)) <= 1)) return [];
    return [`${name}: ${place.join()} -> ${now.join()}`];
  });
}

for (const [room, viewport] of Object.entries(SIZES)) {
  test.describe(`on a ${room} page`, () => {
    test.use({ viewport });

    test('no value of any slider moves anything', async ({ page }) => {
      await openScripted(page, 'more');
      const before = await places(page);
      const sliders = await usableSliders(page);
      // Eight levels, of which some have two ends, and the settings of the whole sound.
      expect(sliders.length).toBeGreaterThanOrEqual(20);

      for (const slider of sliders) {
        await slider.focus();
        for (const key of ['Home', ...Array<string>(10).fill('PageUp'), 'End']) {
          await page.keyboard.press(key);
          expect(moved(before, await places(page))).toEqual([]);
        }
        expect(await slider.evaluate((input) => input === document.activeElement)).toBe(true);
      }
    });

    test('no message moves anything', async ({ page }) => {
      await openScripted(page, 'playing');
      const before = await places(page);
      for (const name of ['Stay like this', 'Move on', 'Less of that', 'Record', 'Still']) {
        await page.getByRole('button', { name, exact: true }).click();
        for (let look = 0; look < 6; look++) {
          expect(moved(before, await places(page)), `after ${name}`).toEqual([]);
          await page.waitForTimeout(60);
        }
      }
    });

    test('nothing in the sheet of scenes moves anything', async ({ page, browserName }) => {
      await allowClipboard(page, browserName);
      await openScripted(page, 'playing');
      await page.getByRole('button', { name: 'Your scenes' }).click();
      const note = page.locator('.sheet .note');
      // In Chromium the tests before this one leave theirs.
      await writeClipboard(page, 'something else');
      await expect(note).toBeVisible();
      const before = await places(page);
      for (const [name, message] of [
        ['Import from clipboard', 'There is no scene in the clipboard.'],
        ['Copy as a link', 'Link copied.'],
        ['Import from clipboard', 'Scene imported.'],
      ] as const) {
        await page.getByRole('button', { name }).click();
        await expect(note).toHaveText(message);
        expect(moved(before, await places(page)), message).toEqual([]);
      }
    });

    test('saving a stretch and ending a recording move nothing', async ({ page }) => {
      await openScripted(page, 'recording');
      const before = await places(page);
      const expectStill = async (when: string) => {
        expect(moved(before, await places(page)), when).toEqual([]);
      };
      await page.getByRole('button', { name: 'Save a stretch' }).click();
      await page.getByRole('button', { name: 'Audio' }).click();
      const cancel = page.getByRole('button', { name: /^Cancel, \d+%$/ });
      await expect(cancel).toBeVisible();
      await page.getByRole('button', { name: /^Stop/ }).click();
      const saved = page.getByText(/^Saved soundscape/);
      while (!(await saved.isVisible())) await expectStill('while it is saved');
      await expectStill('once it is saved');
      await expect(page.getByText(/^Recorded/)).toBeVisible({ timeout: 15_000 });
      await expectStill('when the recording is offered again');
      await page.getByRole('button', { name: 'Download' }).click();
      await expect(page.getByText('Did the file arrive?')).toBeVisible();
      await expectStill('once it was downloaded');
      await page.getByRole('button', { name: 'Discard' }).click();
      await expectStill('after that');
    });

    test('no question moves anything', async ({ page }) => {
      await openScripted(page, 'playing');
      const before = await places(page);
      for (const name of ['Back 5 minutes', 'Save a stretch']) {
        await page.getByRole('button', { name }).click();
        await expect(page.getByRole('group', { name: /^(Go back|Save) 5 min/ })).toBeVisible();
        expect(moved(before, await places(page)), name).toEqual([]);
        await page.keyboard.press('Escape');
        await expect(page.getByRole('group', { name: /^(Go back|Save) 5 min/ })).toBeHidden();
        expect(moved(before, await places(page)), `after ${name}`).toEqual([]);
      }
    });

    for (const isReversed of [false, true]) {
      const manner = isReversed ? 'and closing them midway ' : '';
      test(`opening the controls ${manner}moves names sideways only`, async ({ page }) => {
        await openScripted(page, 'playing');
        const frames = await page.evaluate(async (isReversed) => {
          const press = () => {
            [...document.querySelectorAll('button')]
              .find(({ textContent }) => /(More|Fewer) controls/.test(textContent))
              ?.click();
          };
          const names = [...document.querySelectorAll('.element')];
          const stage = document.querySelector('.stage');
          const look = () => ({
            height: stage?.getBoundingClientRect().height,
            names: names.map((name) => {
              const { left, top } = name.getBoundingClientRect();
              return { left, top: top + scrollY, isThere: name.isConnected };
            }),
          });
          const frames = [look()];
          const from = frames[0]?.names[0]?.left ?? 0;
          const start = performance.now();
          let hasTurned = !isReversed;
          let still = 0;
          press();
          // On a slow machine the movement takes longer, because every frame moves only so far.
          while (still < 20 && performance.now() - start < 20_000) {
            await new Promise(requestAnimationFrame);
            const last = frames.at(-1)?.names[0]?.left;
            const frame = look();
            frames.push(frame);
            const left = frame.names[0]?.left ?? from;
            still = left === last ? still + 1 : 0;
            if (!hasTurned && Math.abs(left - from) > 20) {
              hasTurned = true;
              press();
            }
          }
          return frames;
        }, isReversed);

        const first = frames[0];
        expect(first?.names).toHaveLength(8);
        for (const { height, names } of frames) {
          expect(height).toBe(first?.height);
          expect(names.map(({ top }) => top)).toEqual(first?.names.map(({ top }) => top));
          expect(names.every(({ isThere }) => isThere)).toBe(true);
        }
        const lefts = frames.map(({ names }) => names[0]?.left ?? 0);
        const span = Math.max(...lefts) - Math.min(...lefts);
        expect(span).toBeGreaterThan(20);
        if (isReversed) expect(lefts.at(-1)).toBeCloseTo(lefts[0] ?? 0, 0);
        else expect(Math.abs((lefts.at(-1) ?? 0) - (lefts[0] ?? 0))).toBeGreaterThan(100);
      });
    }

    test('only the pointer moves a slider that it holds', async ({ page }) => {
      await openScripted(page, 'playing');
      const slider = page.locator('.slider', { has: page.getByLabel('Tempo') });
      await slider.scrollIntoViewIfNeeded();
      const box = await slider.boundingBox();
      if (!box) throw new Error('the slider is not visible');
      const y = box.y + box.height / 2;
      const value = () => page.getByLabel('Tempo').evaluate((input: HTMLInputElement) => input.valueAsNumber);

      await page.mouse.move(box.x + 18, y);
      await page.mouse.down();
      const values: number[] = [];
      for (let step = 0; step <= 20; step++) {
        await page.mouse.move(box.x + 18 + ((box.width - 36) * step) / 20, y);
        const now = await value();
        // The session answers in between, a little late.
        await page.waitForTimeout(40);
        expect(await value()).toBe(now);
        values.push(now);
      }
      await page.mouse.up();

      expect(values).toEqual(values.toSorted((a, b) => a - b));
      expect(values[0]).toBeLessThan(35);
      expect(values.at(-1)).toBeGreaterThan(115);
      expect(await slider.boundingBox()).toEqual(box);
    });
  });
}

test('the timeline is as high with the controls open as closed', async ({ page }) => {
  await openScripted(page, 'playing');
  const stage = page.getByRole('region', { name: 'Timeline' });
  const closed = await stage.boundingBox();
  await page.getByRole('button', { name: 'More controls' }).click();
  await waitForStillness(page);

  expect(await stage.boundingBox()).toEqual(closed);
});
