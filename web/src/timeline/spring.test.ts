import { expect, test } from 'vitest';
import { Spring } from './spring';

function settle(spring: Spring): number[] {
  const path = [spring.value];
  while (!spring.isResting && path.length < 1000) {
    spring.step(1 / 60);
    path.push(spring.value);
  }
  return path;
}

test('a spring comes to rest at its target without going past it', () => {
  const spring = new Spring(12);
  spring.aim(1);
  const path = settle(spring);

  expect(spring.value).toBe(1);
  expect(Math.max(...path)).toBe(1);
  // About a second.
  expect(path.length).toBeLessThan(80);
});

test('a spring that turns round midway does not jump', () => {
  const spring = new Spring(12);
  spring.aim(1);
  for (let frame = 0; frame < 10; frame++) spring.step(1 / 60);
  spring.aim(0);
  const path = settle(spring);

  expect(spring.value).toBe(0);
  const steps = path.slice(1).map((value, index) => Math.abs(value - (path[index] ?? 0)));
  expect(Math.max(...steps)).toBeLessThan(0.1);
});
