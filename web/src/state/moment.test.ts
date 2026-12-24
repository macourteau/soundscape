import { expect, test } from 'vitest';
import { at, change, CONTROLS, harmony } from '../testing/fakes';
import { isSameMoment, momentAt } from './moment';
import { scoreOf } from './score';

const IN_G = { ...CONTROLS, key: 7 };
const PICK = change(10, { key: 7 });

test('a key is on its way from the pick until the harmony gets there', () => {
  const score = scoreOf([harmony(0), harmony(50, { key: 7 })]);

  expect(momentAt(score, [PICK], IN_G, 11)).toMatchObject({ key: 2, keyIsComing: true });
  expect(momentAt(score, [PICK], IN_G, 50)).toMatchObject({ key: 7, keyIsComing: false });
});

test('a key that has arrived once and wanders is not on its way', () => {
  const score = scoreOf([harmony(0), harmony(50, { key: 7 }), harmony(90, { key: 2 })]);

  expect(momentAt(score, [PICK], IN_G, 95)).toMatchObject({ key: 2, keyIsComing: false });
});

test('a visit before the pick does not count as an arrival', () => {
  const score = scoreOf([harmony(0, { key: 7 }), harmony(5, { key: 2 })]);

  expect(momentAt(score, [PICK], IN_G, 11)?.keyIsComing).toBe(true);
});

test('the engine moving to another mode by itself is no pick', () => {
  const score = scoreOf([harmony(0, { mode: 'minor' })]);

  expect(momentAt(score, [], CONTROLS, 5)).toMatchObject({ mode: 'minor', modeIsComing: false });
});

test('the instruments are those that play at the moment', () => {
  const event = { instrument: { element: 'bells', instrument: 'bronze', gradual: false } } as const;
  const score = scoreOf([harmony(0), { time: at(3), event }]);

  const before = momentAt(score, [], CONTROLS, 2);
  const after = momentAt(score, [], CONTROLS, 3);
  expect(before?.instruments.bells).toBeUndefined();
  expect(after?.instruments.bells).toBe('bronze');
  expect(isSameMoment(before, after)).toBe(false);
  expect(isSameMoment(after, momentAt(score, [], CONTROLS, 4))).toBe(true);
});

test('before any harmony nothing is known', () => {
  expect(momentAt(scoreOf([]), [], CONTROLS, 5)).toBeUndefined();
});
