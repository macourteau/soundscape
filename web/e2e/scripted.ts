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
  const isSilent = ['first', 'failed', 'unreadable'].includes(state);
  await page.getByRole('button', { name: isSilent ? 'Play' : 'Pause' }).waitFor();
  if (state !== 'more') return;
  await page.getByRole('button', { name: 'Fewer controls' }).waitFor();
  await waitForStillness(page);
}

/** Waits until the controls of the sounds have finished sliding. */
export async function waitForStillness(page: Page): Promise<void> {
  const present = () =>
    page.locator('.stage').evaluate((stage) => getComputedStyle(stage).getPropertyValue('--present'));
  let before: string;
  do {
    before = await present();
    await page.waitForTimeout(200);
  } while (before !== (await present()));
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
