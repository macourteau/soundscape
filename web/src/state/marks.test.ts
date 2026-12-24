import { expect, test } from 'vitest';
import { at, change } from '../testing/fakes';
import { changeMarks, marksBetween } from './marks';

test('one movement of a slider is one mark with the last value', () => {
  const steps = [0, 1, 2, 3, 4, 5, 6].map((step) => change(10 + step, { reverb: step }));

  expect(changeMarks(steps, [])).toMatchObject([{ start: 10, changes: [{ reverb: 6 }] }]);
});

test('the same slider moved again later has another mark', () => {
  const marks = changeMarks([change(10, { reverb: 1 }), change(14, { reverb: 2 })], []);

  expect(marks.map(({ start }) => start)).toEqual([10, 14]);
});

test('different sliders have different marks, unless they changed together', () => {
  const apart = changeMarks([change(10, { reverb: 1 }), change(12, { echo: 2 })], []);
  expect(apart).toHaveLength(2);

  const together = changeMarks([change(10, { reverb: 1 }), change(10.2, { echo: 2 })], []);
  expect(together).toMatchObject([{ changes: [{ reverb: 1 }, { echo: 2 }] }]);
});

test('a button owns the changes that it caused', () => {
  const press = { time: at(10), what: { scene: 'Still' } };
  const marks = changeMarks(
    [change(5, { echo: 1 }), change(10, { reverb: 1 }), change(10, { tempo: 50_000 })],
    [press],
  );

  expect(marks).toMatchObject([
    { start: 5 },
    { start: 10, pressed: press, changes: [{ reverb: 1 }, { tempo: 50_000 }] },
  ]);
});

test('what was done at a moment itself was not done since', () => {
  const marks = changeMarks([change(0, { reverb: 1 }), change(9, { echo: 2 })], []);

  expect(marksBetween(marks, 0, 9)).toMatchObject([{ start: 9 }]);
  expect(marksBetween(marks, 0, 8)).toEqual([]);
});
