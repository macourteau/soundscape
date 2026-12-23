import { describe, expect, test } from 'vitest';
import { levelCurve } from '../state/levels';
import { changeMarks } from '../state/marks';
import { scoreOf } from '../state/score';
import { at, change } from '../testing/fakes';
import { previewOfChoice } from './preview';

/** The noise was turned up from 0.1 to 0.5 at 60 seconds. */
const LEVELS = levelCurve(
  [0, 59, 60, 120].map((second) => ({
    time: at(second),
    levels: [second < 60 ? 100 : 500, 300 + second, 0, 0, 0, 0, 0, 0],
  })),
  () => 0,
);
const LOUDER = change(60, { level: { element: 'noise', range: { low: 500, high: 500 } } });

function preview(choice: Parameters<typeof previewOfChoice>[0], changes = [LOUDER]) {
  const known = { score: scoreOf([]), levels: LEVELS, marks: changeMarks(changes, []) };
  return previewOfChoice(choice, known, 10, 120);
}

describe('after a change of a level', () => {
  test('a replay looks like what was heard', () => {
    const { manner, levels } = preview('replayChanges');
    expect([manner, levels('noise', 20), levels('noise', 100)]).toEqual(['exact', 0.1, 0.5]);
  });

  test('the current settings have the level from the end all along', () => {
    const { manner, levels } = preview('keepCurrent');
    expect([manner, levels('noise', 20), levels('noise', 100)]).toEqual(['exact', 0.5, 0.5]);
  });

  test('the settings from then have the level from the start all along', () => {
    const { manner, levels } = preview('restoreEarlier');
    expect([manner, levels('noise', 20), levels('noise', 100)]).toEqual(['exact', 0.1, 0.1]);
  });

  test('other elements wander as they did', () => {
    expect(preview('keepCurrent').levels('tunedNoise', 59)).toBeCloseTo(0.359);
  });
});

test('after a change that leads to other notes only the replay is certain', () => {
  const tempo = [change(60, { tempo: 90_000 })];

  expect(preview('replayChanges', tempo).manner).toBe('exact');
  expect(preview('keepCurrent', tempo).manner).toBe('guess');
  expect(preview('restoreEarlier', tempo).manner).toBe('guess');
});

test('a change before the stretch makes no difference', () => {
  expect(preview('keepCurrent', [change(5, { tempo: 90_000 })]).manner).toBe('exact');
});
