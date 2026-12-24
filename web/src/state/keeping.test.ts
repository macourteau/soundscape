import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { FakeSound, stubBrowser } from '../testing/fakes';
import { Keeping } from './keeping';
import { NoticePlace } from './notices';
import { SoundModel } from './sound-model';

let sound: FakeSound;
let kept: NoticePlace;
let keeping: Keeping;

beforeEach(() => {
  stubBrowser();
  sound = new FakeSound();
  kept = new NoticePlace();
  keeping = new Keeping(new SoundModel(sound.start), kept);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

test('the last five minutes are offered to be saved', () => {
  sound.begin(1000);
  keeping.selectRecent();
  expect(keeping.stretch.value).toEqual({ from: 700, to: 1000 });
});

test('after a seek to the start, the first seconds are offered', () => {
  sound.begin(1000);
  sound.tell({ moved: { frame: 0, time: 0, dropped: false } });
  keeping.selectRecent();
  expect(keeping.stretch.value).toEqual({ from: 0, to: 5 });
});

test('nothing is offered while there is too little to save', () => {
  sound.begin(4.9);
  keeping.selectRecent();
  expect(keeping.stretch.value).toBeUndefined();
  expect(kept.current.value?.text).toBe('There is too little to save yet.');

  sound.begin(5);
  keeping.selectRecent();
  expect(keeping.stretch.value).toEqual({ from: 0, to: 5 });
});
