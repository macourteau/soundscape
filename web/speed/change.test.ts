import { expect, test } from 'vitest';

import { change, isTooSlow, percent } from './change.ts';

test('only the fastest runs count', () => {
  const times = { before: [30, 20, 24], after: [21, 90, 22] };
  expect(change(times)).toBeCloseTo(0.05);
  expect(change({ before: times.after, after: times.before })).toBeCloseTo(-1 / 21);
});

test('a build may be slower by the limit, and faster by anything', () => {
  expect(isTooSlow({ before: [100], after: [101.9] }, 2)).toBe(false);
  expect(isTooSlow({ before: [100], after: [102.1] }, 2)).toBe(true);
  expect(isTooSlow({ before: [100], after: [102.1] }, 3)).toBe(false);
  expect(isTooSlow({ before: [100], after: [50] }, 2)).toBe(false);
});

test('without a measurement nothing passes', () => {
  expect(isTooSlow({ before: [], after: [] }, 2)).toBe(true);
  expect(isTooSlow({ before: [NaN], after: [1] }, 2)).toBe(true);
});

test('the change has a sign', () => {
  expect([0.0512, -0.0149, 0].map(percent)).toEqual(['+5.1%', '-1.5%', '+0.0%']);
});
