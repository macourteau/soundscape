import { spawnSync } from 'node:child_process';

import { expect, test } from 'vitest';

import { gainsFor, LoudnessMeter } from './loudness.ts';
import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';

const frames = 9 * QUANTA_PER_SECOND * QUANTUM;

/** A chord that gets louder, with pauses, which a gate leaves out. Louder on the left. */
const chord = [0, 1].map((channel) => {
  return Float32Array.from({ length: frames }, (_, frame) => chordAt(frame, channel));
});
const sound = (gain: number) => (frame: number, channel: number) => {
  return gain * (chord[channel]?.[frame] ?? 0);
};

function chordAt(frame: number, channel: number): number {
  const time = frame / 48_000;
  if (time % 3 > 2) return 0;
  const tones = [110, 440, 3000].map((hertz) =>
    Math.sin(2 * Math.PI * hertz * (1 + channel / 100) * time),
  );
  return (
    (((tones[0] ?? 0) + (tones[1] ?? 0) + (tones[2] ?? 0) / 4) * (1 - channel / 2) * (1 + time)) /
    13
  );
}

function measure(sample: (frame: number, channel: number) => number) {
  const meter = new LoudnessMeter();
  for (let first = 0; first < frames; first += QUANTUM) {
    meter.add(
      Float32Array.from({ length: 2 * QUANTUM }, (_, i) => {
        return sample(first + (i % QUANTUM), Math.floor(i / QUANTUM));
      }),
    );
  }
  return meter.loudness;
}

test('agrees with the meter of ffmpeg', () => {
  const interleaved = Float32Array.from({ length: 2 * frames }, (_, i) => {
    return sound(0.2)(Math.floor(i / 2), i % 2);
  });
  const input = ['-f', 'f32le', '-ar', '48000', '-ac', '2', '-i', '-'];
  const options = ['-hide_banner', '-nostats', ...input, '-af', 'ebur128', '-f', 'null', '-'];
  const { stderr } = spawnSync('ffmpeg', options, {
    input: new Uint8Array(interleaved.buffer),
    encoding: 'utf8',
    maxBuffer: 1e8,
  });
  const summary = stderr.slice(stderr.lastIndexOf('Summary:'));
  const theirs = Number(/I:\s+(-?[\d.]+) LUFS/.exec(summary)?.[1]);
  expect(theirs).toBeLessThan(-10);
  // It prints one decimal.
  expect(Math.abs(measure(sound(0.2)).lufs - theirs)).toBeLessThan(0.1);
});

test('silence has no loudness', () => {
  expect(measure(() => 0)).toEqual({ lufs: -Infinity, peak: 0 });
});

test('matched versions are equally loud, and none comes near full scale', () => {
  const sounds = [0.02, 0.1, 0.5].map(sound);
  const gains = gainsFor(sounds.map(measure), true);
  const results = sounds.map((sample, index) => {
    return measure((frame, channel) => sample(frame, channel) * (gains[index] ?? NaN));
  });
  for (const { lufs } of results) expect(lufs).toBeCloseTo(results[0]?.lufs ?? NaN, 2);
  expect(Math.max(...results.map(({ peak }) => peak))).toBeLessThan(10 ** (-2.9 / 20));
});

test('a version with high peaks makes all of them quieter, not only itself', () => {
  const gains = gainsFor(
    [
      { lufs: -27, peak: 0.1 },
      { lufs: -37, peak: 0.7 },
    ],
    true,
  );
  expect((gains[1] ?? NaN) / (gains[0] ?? NaN)).toBeCloseTo(10 ** (10 / 20));
  expect(0.7 * (gains[1] ?? NaN)).toBeCloseTo(10 ** (-3 / 20));
});

test('without matching, all have the same gain', () => {
  const gains = gainsFor(
    [
      { lufs: -20, peak: 0.3 },
      { lufs: -30, peak: 0.1 },
    ],
    false,
  );
  expect(gains[0]).toBeCloseTo(10 ** (-7 / 20));
  expect(gains[1]).toBe(gains[0]);
});

test('a version in which nothing sounds upsets nothing', () => {
  const silent = { lufs: -Infinity, peak: 0 };
  expect(gainsFor([silent, silent], true)).toEqual([1, 1]);
  const [first, second] = gainsFor([silent, { lufs: -27, peak: 0.1 }], true);
  expect(first).toBeCloseTo(1);
  expect(second).toBeCloseTo(1);
});
