import { expect, test } from 'vitest';
import { LEAD } from '../testing/fakes';
import { Hearing } from './heard';

const NOISE = { change: { time: 0, change: { reverb: 1 } } };
const LATER = { change: { time: 0, change: { reverb: 2 } } };

test('an update waits until the sound it arrived with is heard', () => {
  const hearing = new Hearing();
  hearing.add(NOISE, 1000);

  expect(hearing.take(1000 + LEAD - 1, true)).toEqual([]);
  expect(hearing.take(1000 + LEAD, true)).toEqual([NOISE]);
  expect(hearing.take(1000 + LEAD, true)).toEqual([]);
});

test('a move of playback is heard at its own frame, and what follows not before it', () => {
  const hearing = new Hearing();
  const move = { moved: { frame: 50_000, time: 480_000, dropped: false } };
  hearing.add(move, 1000);
  hearing.add(LATER, 1000);

  expect(hearing.take(49_999, true)).toEqual([]);
  expect(hearing.position(49_999)).toBe(49_999);
  expect(hearing.take(50_000, true)).toEqual([move, LATER]);
  expect(hearing.position(50_100)).toBe(480_100);
});

test('while playback is paused, updates show at once', () => {
  const hearing = new Hearing();
  hearing.add(NOISE, 1000);

  expect(hearing.take(1000, false)).toEqual([NOISE]);
});

test('a pause does not hurry a move that will be heard after it', () => {
  const hearing = new Hearing();
  hearing.add({ moved: { frame: 50_000, time: 0, dropped: false } }, 1000);
  hearing.add(NOISE, 1000);

  expect(hearing.take(1000, false)).toEqual([]);
});

test('a move that drops what was not heard yet counts at once during a pause', () => {
  const hearing = new Hearing();
  const move = { moved: { frame: 50_000, time: 480_000, dropped: true } };
  hearing.add(move, 1000);

  expect(hearing.take(1000, false)).toEqual([move]);
  expect(hearing.position(1000)).toBe(480_000);
});
