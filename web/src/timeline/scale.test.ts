import { describe, expect, test } from 'vitest';
import { AHEAD, TimeScale } from './scale';

describe('the scale of the timeline', () => {
  const scale = new TimeScale(0, 1200, 1000, 60);

  test('puts the start at the left edge, the present at the width and the plan after it', () => {
    expect(scale.x(0)).toBeCloseTo(0);
    expect(scale.x(1200)).toBe(1000);
    expect(scale.x(1200 + AHEAD)).toBeCloseTo(1060);
  });

  test('gives recent time more room than old time', () => {
    expect(scale.x(1200) - scale.x(1140)).toBeGreaterThan(4 * (scale.x(60) - scale.x(0)));
  });

  test('finds the moment at a place', () => {
    for (const time of [0, 30, 700, 1199, 1200, 1210]) {
      expect(scale.time(scale.x(time))).toBeCloseTo(time);
    }
  });

  test('never stretches a short past over the whole width', () => {
    expect(new TimeScale(0, 60, 1000, 60).x(0)).toBeGreaterThan(500);
  });

  test('shows an hour at most', () => {
    expect(new TimeScale(0, 9000, 1000, 60).x(5400)).toBeCloseTo(0);
  });
});
