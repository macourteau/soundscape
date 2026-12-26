import { expect, test } from 'vitest';

import { crossfade, type Stereo } from './crossfade.ts';

const FRAMES = 768;
const PARTS = 12;
const TRIALS = 400;

/** Noise that is the same in every run. */
function noise(): () => number {
  let state = 1;
  return () => {
    state = Math.imul(state, 48271) % 0x7fffffff;
    return state / 0x7fffffff;
  };
}

/** Two pieces of noise of equal power that are this much alike, from -1 to 1. */
function pair(alike: number, random: () => number): [Stereo, Stereo] {
  const channels = [0, 1].map(() => {
    const from = Float32Array.from({ length: FRAMES }, random);
    const own = Float32Array.from({ length: FRAMES }, random);
    return [from, from.map((x, i) => alike * x + Math.sqrt(1 - alike ** 2) * (own[i] ?? 0))];
  });
  const side = (index: number) => ({
    left: channels[0]?.[index] ?? new Float32Array(),
    right: channels[1]?.[index] ?? new Float32Array(),
  });
  return [side(0), side(1)];
}

const decibels = (ratio: number) => 10 * Math.log10(ratio);

/** The power in each part of a crossfade, in decibels above that of its two sides. */
function levels(alike: number, mono = false): number[] {
  const random = noise();
  const powers = new Float64Array(PARTS);
  let usual = 0;
  const heard = ({ left, right }: Stereo, i: number) => {
    const [l, r] = [left[i] ?? 0, right[i] ?? 0];
    return mono ? ((l + r) / 2) ** 2 : (l ** 2 + r ** 2) / 2;
  };
  for (let trial = 0; trial < TRIALS; trial++) {
    const [from, to] = pair(alike, random);
    for (let i = 0; i < FRAMES; i++) usual += (heard(from, i) + heard(to, i)) / 2 / PARTS;
    crossfade(from, to, mono);
    for (let i = 0; i < FRAMES; i++) {
      const part = Math.floor((i / FRAMES) * PARTS);
      powers[part] = (powers[part] ?? 0) + heard(from, i);
    }
  }
  return Array.from(powers, (power) => decibels(power / usual));
}

test.each([
  ['identical', 1],
  ['nearly identical', 0.98],
  ['similar', 0.6],
  ['unrelated', 0],
  ['partly opposite', -0.4],
])('the level neither dips nor rises between %s sounds', (_, alike) => {
  for (const mono of [false, true]) {
    for (const level of levels(alike, mono)) expect(Math.abs(level)).toBeLessThan(0.15);
  }
});

test('a crossfade between identical sounds changes no sample', () => {
  const [from] = pair(0, noise());
  const before = { left: from.left.slice(), right: from.right.slice() };
  crossfade(from, before, false);
  from.left.forEach((sample, i) => {
    expect(sample).toBeCloseTo(before.left[i] ?? NaN, 6);
  });
});

test('between a loud and a quiet sound, the power goes straight from one to the other', () => {
  const random = noise();
  const powers = new Float64Array(PARTS);
  for (let trial = 0; trial < TRIALS; trial++) {
    const [from, to] = pair(0, random);
    to.left.forEach((x, i) => (to.left[i] = x / 4));
    to.right.forEach((x, i) => (to.right[i] = x / 4));
    crossfade(from, to, false);
    from.left.forEach((x, i) => {
      const part = Math.floor((i / FRAMES) * PARTS);
      powers[part] = (powers[part] ?? 0) + x ** 2;
    });
  }
  const falling = powers.every((power, part) => part === 0 || power < (powers[part - 1] ?? 0));
  expect(falling, powers.join(' ')).toBe(true);
});

test('opposite sounds cancel for a moment instead of blowing up what is left', () => {
  const [from] = pair(0, noise());
  const to = { left: from.left.map((x) => -x), right: from.right.map((x) => -x) };
  const loudest = Math.max(...from.left.map(Math.abs));
  crossfade(from, to, false);
  expect(Math.max(...from.left.map(Math.abs))).toBeLessThanOrEqual(loudest * 1.01);
});

test('silence on either side or on both is no trouble', () => {
  const silence = () => ({ left: new Float32Array(FRAMES), right: new Float32Array(FRAMES) });
  const both = silence();
  crossfade(both, silence(), false);
  expect(both.left.every((x) => x === 0)).toBe(true);

  const [sound] = pair(0, noise());
  const rising = silence();
  crossfade(rising, sound, false);
  expect(rising.left.every(Number.isFinite)).toBe(true);
  expect(Math.abs(rising.left[0] ?? NaN)).toBeLessThan(0.01);
  expect(rising.left.at(-1)).toBeCloseTo(sound.left.at(-1) ?? NaN, 4);
});
