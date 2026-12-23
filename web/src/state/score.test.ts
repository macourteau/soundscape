import { expect, test } from 'vitest';
import { at, harmony, noteOff, noteOn } from '../testing/fakes';
import { lastAt, scoreOf } from './score';

const G7 = { root: 7, tones: [7, 11, 2, 5] };

test('notes last until their release, in the colour of their chord', () => {
  const score = scoreOf([
    harmony(0),
    noteOn(1, 1, { pitch: 74 }),
    harmony(2, { chord: G7 }),
    noteOn(3, 2, { pitch: 71 }),
    noteOff(4, 1),
  ]);

  const [dorian, seventh] = score.chords;
  expect(dorian?.hue).not.toBe(seventh?.hue);
  expect(score.notes.bells).toEqual([
    { start: 1, end: 4, pitch: 74, hue: dorian?.hue, interval: 0 },
    { start: 3, end: undefined, pitch: 71, hue: seventh?.hue, interval: 4 },
  ]);
});

test('a harmony that is planned again with the same result is one chord', () => {
  const score = scoreOf([harmony(0), harmony(1), harmony(2, { chord: G7 }), harmony(3)]);

  expect(score.chords.map(({ start, name }) => [start, name])).toEqual([
    [0, 'Dm7'],
    [2, 'G7'],
    [3, 'Dm7'],
  ]);
});

test('instruments replace each other', () => {
  const instrument = (seconds: number, name: 'bronze' | 'smallGlass') => ({
    time: at(seconds),
    event: { instrument: { element: 'bells' as const, instrument: name, gradual: false } },
  });
  const { bells } = scoreOf([instrument(0, 'bronze'), instrument(9, 'smallGlass')]).instruments;

  expect(lastAt(bells, 8.9)?.instrument).toBe('bronze');
  expect(lastAt(bells, 9)?.instrument).toBe('smallGlass');
  expect(lastAt(bells, -1)).toBeUndefined();
});
