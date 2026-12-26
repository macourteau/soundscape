import { readFileSync } from 'node:fs';

import { expect, test } from 'vitest';

import { parseSession } from './session.ts';

const block = { id: 'pads', title: 'Pads', build: 'main', versions: [{ id: 'one' }] };
const session = (changes: object) => ({ title: 'Test', blocks: [{ ...block, ...changes }] });
const firstBlock = (changes: object) => parseSession(session(changes)).blocks[0];

test('what a block says holds for its versions, unless they say something else', () => {
  const parsed = firstBlock({
    seed: 7,
    start: '4:45',
    scene: 'glass',
    versions: [{ id: 'one' }, { id: 'two', name: 'Two', build: 'mix', seed: 0, start: '1.5' }],
  });
  expect(parsed).toMatchObject({ listen: '', view: 'mix', matchLoudness: true, hiddenPair: false });
  expect(parsed?.versions).toEqual([
    { id: 'one', name: 'one', build: 'main', scene: 'Glass', seed: 7, start: 285 * 375, steps: [] },
    { id: 'two', name: 'Two', build: 'mix', scene: 'Glass', seed: 0, start: 563, steps: [] },
  ]);
});

test('changes are those of the command line, first of the block and then of the version', () => {
  const parsed = firstBlock({
    changes: [{ at: '0:30', set: { tempo: 72_000 } }, { set: { reverb: 100 } }],
    versions: [
      {
        id: 'one',
        changes: [
          { set: { reverb: 500 } },
          { at: '1:00', scene: 'still' },
          { at: '1:30.001', press: 'moveOn' },
        ],
      },
    ],
  });
  expect(parsed?.versions[0]?.steps).toEqual([
    { at: 0, command: { setControl: { reverb: 100 } } },
    { at: 0, command: { setControl: { reverb: 500 } } },
    { at: 30 * 375, command: { setControl: { tempo: 72_000 } } },
    { at: 60 * 375, command: { changeScene: { name: 'Still' } } },
    { at: 90 * 375 + 1, command: 'moveOn' },
  ]);
});

test('an instrument is short for the only one that the element may use', () => {
  const parsed = firstBlock({
    element: 'pads',
    versions: [{ id: 'one', instrument: 'bowedMetal' }],
  });
  const allowed = { instruments: { element: 'pads', allowed: ['bowedMetal'] } };
  expect(parsed?.versions[0]?.steps).toEqual([{ at: 0, command: { setControl: allowed } }]);
});

const versions = (count: number) => Array.from({ length: count }, (_, i) => ({ id: String(i) }));

test.each([
  [{ versions: versions(9) }, 'Block pads has 9 versions, and there is room for 8'],
  [
    { versions: versions(8), hiddenPair: true },
    'Block pads has 8 versions, and there is room for 7',
  ],
  [{ versions: [] }, 'Block pads needs at least one version'],
  [{ versions: [{ id: 'a' }, { id: 'a' }] }, 'Two versions of block pads have the id a'],
  [{ build: undefined }, 'Block pads needs a text as `build`'],
  [{ sed: 3 }, 'Block 1 has an unknown field `sed`'],
  [{ seed: 1.5 }, 'Version one of block pads needs a whole number from 0 to 4294967295 as `seed`'],
  [{ start: '1:75' }, 'Block pads needs less than 60 minutes and seconds in `start`'],
  [{ start: 'soon' }, 'Block pads needs a time such as 1:02:03, 2:03 or 3.5 as `start`'],
  [{ element: 'flute' }, /^Block pads needs one of noise, .* as `element`$/],
  [{ view: 'alone' }, 'Block pads needs an `element` to be heard alone'],
  [{ versions: [{ id: 'one', instrument: 'round' }] }, /does not say of which `element`/],
  [{ changes: [{ at: '1:00' }] }, 'Change 1 of block pads needs one of `set`, `scene` and `press`'],
  [{ element: 'pads', changes: [{ scene: 'still' }] }, /changes the scene/],
])('says what is wrong in %j', (changes, message) => {
  expect(() => firstBlock(changes)).toThrow(message);
});

test('the example is a valid session', () => {
  const example = readFileSync(new URL('./example.json', import.meta.url), 'utf8');
  expect(parseSession(JSON.parse(example)).blocks).toHaveLength(3);
});
