import { expect, test } from 'vitest';
import { levelCurve } from '../state/levels';
import { scoreOf } from '../state/score';
import { CONTROLS } from '../testing/fakes';
import { guessMusic } from './guess';

test('the same controls always give the same music', () => {
  expect(guessMusic(CONTROLS, 0, 300)).toEqual(guessMusic(CONTROLS, 0, 300));
});

test('an element that is off plays nothing', () => {
  const level = { ...CONTROLS.level, bells: { low: 0, high: 0 } };
  const { notes } = scoreOf(guessMusic({ ...CONTROLS, level }, 0, 600).events);

  expect(notes.bells).toEqual([]);
  expect(notes.leads.length).toBeGreaterThan(0);
});

test('more eventfulness means more bells', () => {
  const bells = (eventfulness: number) =>
    scoreOf(guessMusic({ ...CONTROLS, eventfulness }, 0, 1200).events).notes.bells.length;

  expect(bells(900)).toBeGreaterThan(bells(100));
});

test('levels stay in their range', () => {
  const { levels } = guessMusic(CONTROLS, 0, 600);
  const curve = levelCurve(levels, () => 0);
  const heard = levels.map((_, second) => curve('pads', second));

  expect(Math.min(...heard)).toBeGreaterThanOrEqual(0.55);
  expect(Math.max(...heard)).toBeLessThanOrEqual(0.8);
  expect(curve('drone', 300)).toBeCloseTo(0.6);
});
