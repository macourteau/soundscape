import { describe, expect, test } from 'vitest';
import { CONTROLS } from '../testing/fakes';
import { allChanges, controlName, controlsFrom, keepsNotes, rangeAround } from './controls';

test('all changes together set all controls', () => {
  expect(controlsFrom(allChanges(CONTROLS))).toEqual(CONTROLS);
});

test('no two controls share a name', () => {
  const names = allChanges(CONTROLS).map(controlName);

  expect(new Set(names).size).toBe(names.length);
});

test('only changes of the sound keep the notes', () => {
  const level = (high: number) => ({
    level: { element: 'bells' as const, range: { low: 0, high } },
  });

  expect(keepsNotes({ brightness: 1 })).toBe(true);
  expect(keepsNotes(level(1))).toBe(true);
  // An element that is off plays no notes.
  expect(keepsNotes(level(0))).toBe(false);
  expect(keepsNotes({ tempo: 60_000 })).toBe(false);
  expect(keepsNotes({ key: 1 })).toBe(false);
});

describe('a range around a middle', () => {
  test('has the width that was asked for', () => {
    expect(rangeAround(0.5, 0.24)).toEqual({ low: 380, high: 620 });
  });

  test('keeps its middle and stays on the scale near the ends', () => {
    expect(rangeAround(0.1, 0.24)).toEqual({ low: 0, high: 200 });
    expect(rangeAround(0.95, 0.24)).toEqual({ low: 900, high: 1000 });
    expect(rangeAround(0, 0.24)).toEqual({ low: 0, high: 0 });
  });
});
