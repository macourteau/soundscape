import { describe, expect, test } from 'vitest';
import { withChange } from './state/controls';
import { change, CONTROLS } from './testing/fakes';
import { clock, describeMark, describeSound, duration, inWords, listed } from './words';

const D_DORIAN = { key: 2, mode: 'dorian' };

describe('the sentence about the sound', () => {
  test('names what can be heard', () => {
    expect(describeSound(CONTROLS, D_DORIAN)).toEqual([
      'A mellow drone and pads in D dorian,',
      'with a steady bass,',
      'occasional bells and leads, and a touch of noise.',
    ]);
  });

  test('leaves out what is off', () => {
    const off = { low: 0, high: 0 };
    const elements = ['drone', 'pads', 'bass', 'bells', 'leads', 'noise', 'tunedNoise'] as const;
    const silent = elements
      .map((element) => ({ level: { element, range: off } }))
      .reduce(withChange, CONTROLS);

    expect(describeSound(silent, D_DORIAN)).toEqual([
      'A mellow quiet in D dorian,',
      'with no bass,',
      'and no added noise.',
    ]);
  });
});

test('only a level of zero is called off', () => {
  expect(inWords.noise(0)).toBe('off');
  expect(inWords.noise(0.001)).toBe('a trace');
  expect(inWords.noise(1)).toBe('a wall');
});

test.each([
  [0, '0 s'],
  [-30, '30 s'],
  [59.6, '1 min'],
  [125, '2 min 5 s'],
  [600, '10 min'],
  [754, '12 min'],
  [3600, '1 hour'],
  [7200, '2 hours'],
  [28_770, '7 h 59 min'],
])('%d seconds are %s', (seconds, text) => {
  expect(duration(seconds)).toBe(text);
});

test('a stopwatch shows whole seconds', () => {
  expect(clock(9.9)).toBe('0:09');
  expect(clock(134)).toBe('2:14');
});

test('long lists are cut short', () => {
  expect(listed(['a'])).toBe('a');
  expect(listed(['a', 'b', 'c', 'd'])).toBe('a, b, c and d');
  expect(listed(['a', 'b', 'c', 'd', 'e'])).toBe('a, b, c and 2 more');
});

describe('a mark on the timeline', () => {
  const mark = (...changes: Parameters<typeof change>[1][]) => ({ start: 1, changes });

  test('says what one change set', () => {
    expect(describeMark(mark({ brightness: 700 }))).toBe('You changed brightness to bright');
    expect(describeMark(mark({ key: 7 }))).toBe('You changed key to G');
    const instruments = { element: 'bass', allowed: ['sub'] } as const;
    expect(describeMark(mark({ instruments: { ...instruments, allowed: ['sub'] } }))).toBe(
      'You changed bass instrument to sub',
    );
  });

  test('lists several changes', () => {
    expect(describeMark(mark({ brightness: 700 }, { echo: 1 }))).toBe(
      'You changed brightness and echo',
    );
  });

  test('names a button, not what the button changed', () => {
    const press = (what: 'stay' | { scene: string }) => ({
      ...mark({ temperature: 1 }),
      pressed: { time: 1, what },
    });
    expect(describeMark(press('stay'))).toBe('You pressed Stay like this');
    expect(describeMark(press({ scene: 'Deep' }))).toBe('You chose Deep');
  });
});
