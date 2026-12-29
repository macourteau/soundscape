import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { createPage, type Page, PREPARING_SHOWS_AFTER } from './page';
import { FakeSound, stubBrowser } from './testing/fakes';

const GOING_ON = 'Going on from where your last visit ended.';
const PREPARING = 'Preparing the sound, to go on from where your last visit ended.';

let sound: FakeSound;
let page: Page;
/** Every message about the sound, in order. */
let messages: (string | undefined)[];

beforeEach(() => {
  vi.useFakeTimers();
  stubBrowser();
  vi.stubGlobal('window', { addEventListener: vi.fn() });
  vi.stubGlobal('matchMedia', () => ({ matches: false }));
  sound = new FakeSound();
  page = createPage(sound.start);
  messages = [];
  page.said.current.subscribe(() => messages.push(page.said.current.value?.text));
  sound.begin(180);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test('a sound that is ready soon after play is not said to be prepared', () => {
  sound.listener?.onStart('continued');
  page.model.toggle();
  vi.advanceTimersByTime(PREPARING_SHOWS_AFTER - 50);
  sound.listener?.onPrepared();
  vi.advanceTimersByTime(2 * PREPARING_SHOWS_AFTER);
  expect(messages).toEqual([GOING_ON]);
});

test('a sound that takes longer is said to be prepared until it is ready', () => {
  // Play can be pressed before the timeline is read.
  page.model.toggle();
  sound.listener?.onStart('continued');
  vi.advanceTimersByTime(PREPARING_SHOWS_AFTER + 50);
  expect(messages).toEqual([GOING_ON, PREPARING]);
  sound.listener?.onPrepared();
  expect(messages).toEqual([GOING_ON, PREPARING, GOING_ON]);
});

test('nothing is said to be prepared while playback is paused', () => {
  sound.listener?.onStart('continued');
  page.model.toggle();
  vi.advanceTimersByTime(PREPARING_SHOWS_AFTER - 50);
  page.model.toggle();
  vi.advanceTimersByTime(2 * PREPARING_SHOWS_AFTER);
  expect(messages).toEqual([GOING_ON]);
});
