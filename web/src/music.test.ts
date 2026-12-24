import { expect, test } from 'vitest';
import { chordHue, chordName, HUES, instrumentsOf } from './music';

test.each([
  ['Dm7', 2, [2, 5, 9, 0]],
  ['G7', 7, [7, 11, 2, 5]],
  ['Cmaj7', 0, [0, 4, 7, 11]],
  ['Dm', 2, [2, 5, 9]],
  ['F6', 5, [5, 9, 0, 2]],
  ['F6/9', 5, [5, 9, 0, 2, 7]],
  ['Cadd9', 0, [0, 4, 7, 2]],
  ['Am11', 9, [9, 0, 4, 7, 2]],
  ['Dm9', 2, [2, 5, 9, 0, 4]],
  ['Gsus4', 7, [7, 0, 2]],
  ['D7sus2', 2, [2, 4, 9, 0]],
  ['C5', 0, [0, 7]],
  ['Bm7♭5', 11, [11, 2, 5, 9]],
])('%s', (name, root, tones) => {
  expect(chordName({ root, tones })).toBe(name);
});

test('the colour of a chord depends on its place in the key, not on the key', () => {
  const chord = (root: number) => ({ root, tones: [] });
  const plan = { mode: 'dorian', next: chord(0), chordEnds: 0, nextEnds: 0 } as const;
  const home = chordHue({ ...plan, key: 2, chord: chord(2) });

  expect(chordHue({ ...plan, key: 7, chord: chord(7) })).toBe(home);
  expect(chordHue({ ...plan, key: 2, chord: chord(9) })).not.toBe(home);
  for (let root = 0; root < 12; root++) {
    expect(chordHue({ ...plan, key: 0, chord: chord(root) })).toBeLessThan(HUES);
  }
});

test('every element has its own instruments', () => {
  expect(instrumentsOf('bass')).toEqual(['round', 'rubber', 'sub']);
  expect(instrumentsOf('percussion')).toEqual([
    'feltDrums',
    'handDrums',
    'paperDrums',
    'woodDrums',
  ]);
});
