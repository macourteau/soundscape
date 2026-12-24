import type { ElementHandle, Page } from '@playwright/test';
import { SCRIPTED_PAGE } from '../playwright.config';

/** The sizes that the page has a layout of its own for. */
export const SIZES = {
  wide: { width: 1280, height: 800 },
  middle: { width: 900, height: 800 },
  narrow: { width: 390, height: 844 },
};

/** Opens the page in one of the states of `scripted/states.ts`, once nothing moves any more. */
export async function openScripted(page: Page, state: string): Promise<void> {
  // Another state in the same document would only be another place on the page.
  await page.goto('about:blank');
  await page.goto(`${SCRIPTED_PAGE}#${state}`);
  const name = ['first', 'stopped', 'failed', 'unreadable'].includes(state) ? 'Play' : 'Pause';
  await page.getByRole('button', { name, exact: true }).waitFor();
  if (state !== 'more') return;
  await page.getByRole('button', { name: 'Fewer controls' }).waitFor();
  await waitForStillness(page);
}

/** Waits until the controls of the sounds have finished sliding. */
export async function waitForStillness(page: Page): Promise<void> {
  await page.locator('.stage').evaluate(async (stage) => {
    // Counted in frames, because one of them can take long on a slow machine.
    let before = '';
    for (let still = 0; still < 10; ) {
      await new Promise(requestAnimationFrame);
      const present = getComputedStyle(stage).getPropertyValue('--present');
      still = present === before ? still + 1 : 0;
      before = present;
    }
  });
}

/** Where the names of the elements are in one frame, and how high the timeline is. */
export interface Frame {
  height: number | undefined;
  names: { left: number; top: number; isThere: boolean }[];
}

/**
 * Presses the button that opens and closes the controls, a second time once the names have moved a
 * little. Returns every frame until they stand still.
 */
export function pressControls(page: Page, presses: 1 | 2): Promise<Frame[]> {
  return page.evaluate(async (presses) => {
    const press = () => {
      [...document.querySelectorAll('button')]
        .find(({ textContent }) => /(More|Fewer) controls/.test(textContent))
        ?.click();
    };
    const elements = [...document.querySelectorAll('.element')];
    const stage = document.querySelector('.stage');
    const look = (): Frame => ({
      height: stage?.getBoundingClientRect().height,
      names: elements.map((name) => {
        const { left, top } = name.getBoundingClientRect();
        return { left, top: top + scrollY, isThere: name.isConnected };
      }),
    });
    const frames = [look()];
    const from = frames[0]?.names[0]?.left ?? 0;
    let mustTurn = presses === 2;
    let hasMoved = false;
    press();
    // Counted in frames, because on a slow machine the movement takes longer.
    for (let still = 0; still < 20 || mustTurn || !hasMoved; ) {
      await new Promise(requestAnimationFrame);
      const last = frames.at(-1)?.names[0]?.left;
      const frame = look();
      frames.push(frame);
      const now = frame.names[0]?.left ?? from;
      still = now === last ? still + 1 : 0;
      hasMoved ||= now !== from;
      if (mustTurn && Math.abs(now - from) > 20) {
        mustTurn = false;
        press();
      }
    }
    return frames;
  }, presses);
}

/** Every slider for a setting that can be used right now. */
export async function usableSliders(page: Page): Promise<ElementHandle<HTMLInputElement>[]> {
  // Elements, not locators: a range that closes has one input less, and the others keep their order.
  const sliders = await page.locator('input[type=range]').elementHandles();
  const usable: ElementHandle<HTMLInputElement>[] = [];
  for (const slider of sliders as ElementHandle<HTMLInputElement>[]) {
    if (await slider.evaluate((input) => !input.closest('[inert]'))) usable.push(slider);
  }
  return usable;
}
