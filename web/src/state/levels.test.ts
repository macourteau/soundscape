import { expect, test } from 'vitest';
import { at } from '../testing/fakes';
import { levelCurve } from './levels';

const levels = [
  { time: at(1), levels: [100, 0, 0, 0, 0, 0, 0, 0] },
  { time: at(2), levels: [300, 0, 0, 0, 0, 0, 0, 0] },
];

test('a level is read between two records', () => {
  const curve = levelCurve(levels, () => 9);

  expect(curve('noise', 1)).toBeCloseTo(0.1);
  expect(curve('noise', 1.5)).toBeCloseTo(0.2);
  expect(curve('noise', 2)).toBeCloseTo(0.3);
  expect(curve('drone', 1.5)).toBe(0);
});

test('outside the records the nearest one counts', () => {
  const curve = levelCurve(levels, () => 9);

  expect(curve('noise', 0)).toBeCloseTo(0.1);
  expect(curve('noise', 20)).toBeCloseTo(0.3);
});

test('without records the setting counts', () => {
  expect(levelCurve([], () => 0.4)('noise', 3)).toBe(0.4);
});
