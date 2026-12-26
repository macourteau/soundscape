import { describe, expect, test } from 'vitest';

import { FADE, Mixer, type Deck, type Wish } from './mixer.ts';
import { Clock, RESERVE, Tape, TAPE_LENGTH } from './tape.ts';
import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';

/** What a version sounds like at a frame of the block. */
type Sound = (frame: number) => [left: number, right: number];

/** Says at every frame which one it is. Up to 2^24, so does a sample. */
const counting: Sound = (frame) => [frame / 2 ** 24, -frame / 2 ** 24];

const sine = (hertz: number): Sound => {
  return (frame) => {
    const x = 0.5 * Math.sin((2 * Math.PI * hertz * frame) / 48_000);
    return [x, x];
  };
};

function record(tape: Tape, sound: Sound, quanta: number): void {
  for (let i = 0; i < quanta; i++) {
    const first = tape.end * QUANTUM;
    tape.append((quantum) => {
      for (let frame = 0; frame < QUANTUM; frame++) {
        [quantum[frame], quantum[QUANTUM + frame]] = sound(first + frame);
      }
    });
  }
}

/** A mixer with a deck of these versions, that plays the first. */
function setUp(sounds: Sound[], { seconds = 4, gains = sounds.map(() => 1), at = 0 } = {}) {
  const tapes = sounds.map((sound) => {
    const tape = Tape.blank(at);
    record(tape, sound, seconds * QUANTA_PER_SECOND);
    return tape;
  });
  const deck: Deck = { tapes, gains, clock: Clock.at(at) };
  const mixer = new Mixer();
  let wish: Wish = { playing: true, tape: 0, mono: false, loop: undefined };
  const change = (part: Partial<Wish>) => {
    wish = { ...wish, ...part };
    mixer.wish(wish);
  };
  const play = (quanta: number) => {
    const left = new Float32Array(quanta * QUANTUM);
    const right = new Float32Array(quanta * QUANTUM);
    for (let i = 0; i < quanta; i++) {
      const [from, to] = [i * QUANTUM, (i + 1) * QUANTUM];
      mixer.process(left.subarray(from, to), right.subarray(from, to));
    }
    return { left, right };
  };
  mixer.load(deck);
  change({});
  return { mixer, deck, change, play };
}

/** The frames of the block that `counting` says are heard. */
const framesIn = (samples: Float32Array) => Array.from(samples, (x) => Math.round(x * 2 ** 24));

function expectFrames(samples: Float32Array, first: number): void {
  const wrong = framesIn(samples).findIndex((frame, i) => frame !== first + i);
  expect(wrong, `the first wrong frame, counted from ${first}`).toBe(-1);
}

test('every version is heard at the same moment, however often they are switched', () => {
  const { change, play } = setUp([counting, counting, counting]);
  play(FADE);
  let frame = FADE * QUANTUM;
  for (let i = 0; i < 60; i++) {
    change({ tape: (i * 7) % 3 });
    const quanta = 1 + ((i * 5) % 11);
    // Also during the crossfades: both sides are at the same frame.
    expectFrames(play(quanta).left, frame);
    frame += quanta * QUANTUM;
  }
});

test('after a crossfade of 16 ms, only the other version is heard', () => {
  const { change, play } = setUp([
    counting,
    (frame) => counting(frame).map((x) => -x) as [number, number],
  ]);
  play(20);
  change({ tape: 1 });
  play(FADE);
  expect((FADE * QUANTUM) / 48).toBe(16);
  expectFrames(play(10).right, (20 + FADE) * QUANTUM);
});

describe('a switch during a crossfade', () => {
  /** The largest step between two samples. */
  const largestStep = (samples: Float32Array) => {
    return samples.reduce((most, x, i) => {
      return i === 0 ? most : Math.max(most, Math.abs(x - (samples[i - 1] ?? 0)));
    }, 0);
  };

  test('waits until it is over, and then the last wish counts', () => {
    const quiet: Sound = () => [0, 0];
    const { change, play } = setUp([quiet, sine(400), counting]);
    play(20);
    change({ tape: 1 });
    play(2);
    change({ tape: 0 });
    play(1);
    change({ tape: 2 });
    play(FADE - 3 + FADE);
    expectFrames(play(10).left, (20 + 2 * FADE) * QUANTUM);
  });

  test('makes no step in the sound', () => {
    const sounds = [220, 277, 330].map(sine);
    const { change, play } = setUp(sounds);
    play(20);
    const steady = Math.max(
      ...sounds.map((sound) => largestStep(setUp([sound]).play(60).left.slice(1000))),
    );
    // Together they are louder than one, and the gains move besides.
    for (let i = 0; i < 100; i++) {
      change({ tape: (i * 2) % 3 });
      expect(largestStep(play(1 + (i % 7)).left)).toBeLessThan(steady * 2);
    }
  });
});

describe('mono', () => {
  const stereo: Sound = (frame) => {
    return [0.4 * Math.sin(frame / 20), 0.3 * Math.sin(frame / 33)];
  };

  test('is half the sum of both channels, on both sides', () => {
    const { change, play } = setUp([stereo]);
    change({ mono: true });
    play(20);
    const { left, right } = play(4);
    left.forEach((sample, i) => {
      const [l, r] = stereo(20 * QUANTUM + i);
      expect(sample).toBeCloseTo((l + r) / 2, 6);
      expect(right[i]).toBe(sample);
    });
  });

  test('silences what is opposite on both sides, and comes and goes without a step', () => {
    const opposite: Sound = (frame) => [0.5 * Math.sin(frame / 20), -0.5 * Math.sin(frame / 20)];
    const { change, play } = setUp([opposite]);
    play(20);
    change({ mono: true });
    const { left } = play(20);
    const steps = left.map((x, i) => Math.abs(x - (left[i - 1] ?? x)));
    expect(Math.max(...steps)).toBeLessThan(0.5 / 20 + 0.001);
    expect(Math.max(...left.slice(FADE * QUANTUM).map(Math.abs))).toBeLessThan(1e-6);
    change({ mono: false });
    play(FADE);
    expect(Math.max(...play(4).left)).toBeGreaterThan(0.49);
  });
});

test('each version is played with its own gain', () => {
  const steady: Sound = () => [0.1, 0.2];
  const { change, play } = setUp([steady, steady], { gains: [2, 0.5] });
  play(10);
  expect(play(1).right[0]).toBeCloseTo(0.4);
  change({ tape: 1 });
  play(FADE);
  expect(play(1).right[0]).toBeCloseTo(0.1);
});

test('a pause stops at a place and goes on from there', () => {
  const { deck, change, play } = setUp([counting]);
  play(20);
  change({ playing: false });
  play(FADE);
  expect(play(10).left.every((x) => x === 0)).toBe(true);
  const { position } = deck.clock;
  change({ playing: true });
  play(FADE);
  expectFrames(play(5).left, (position + FADE) * QUANTUM);
});

test('jumps, and while paused, too', () => {
  const { mixer, change, play } = setUp([counting]);
  play(50);
  mixer.jump(1000);
  play(FADE);
  expectFrames(play(5).left, (1000 + FADE) * QUANTUM);
  change({ playing: false });
  play(FADE + 1);
  mixer.jump(300);
  play(1);
  change({ playing: true });
  play(FADE);
  expectFrames(play(5).left, (300 + FADE) * QUANTUM);
  expect(mixer.report().gaps).toBe(0);
});

test('a loop repeats exactly its length', () => {
  const { change, play } = setUp([counting]);
  change({ loop: { from: 50, to: 150 } });
  play(150 + FADE);
  for (let turn = 0; turn < 3; turn++) {
    const frames = framesIn(play(100).left);
    expect(frames[0]).toBe((50 + FADE) * QUANTUM);
    expect(frames.slice(0, 5)).toEqual([0, 1, 2, 3, 4].map((i) => (50 + FADE) * QUANTUM + i));
  }
});

describe('when an engine is late', () => {
  test('all versions wait for it, and nothing is skipped', () => {
    const { mixer, deck, play } = setUp([counting, counting], { seconds: 2 });
    const [first, second] = deck.tapes;
    if (!first || !second) throw new Error('no tapes');
    // One of them has more. The one that is not heard has run out.
    record(first, counting, QUANTA_PER_SECOND);
    play(2 * QUANTA_PER_SECOND);
    play(100);
    const { gaps, missing, sounding } = mixer.report();
    expect({ gaps, sounding }).toEqual({ gaps: 1, sounding: false });
    expect(missing).toBeGreaterThan(90);
    const { position } = deck.clock;
    record(second, counting, QUANTA_PER_SECOND);
    play(FADE);
    expectFrames(play(5).left, (position + FADE) * QUANTUM);
    expect(mixer.report().gaps).toBe(1);
  });

  test('a jump to where nothing is ready yet waits there, and is no gap', () => {
    const { mixer, deck, play } = setUp([counting], { seconds: 2 });
    play(20);
    mixer.jump(3 * QUANTA_PER_SECOND);
    play(50);
    expect(deck.clock.position).toBe(3 * QUANTA_PER_SECOND);
    for (const tape of deck.tapes) record(tape, counting, 2 * QUANTA_PER_SECOND);
    play(FADE);
    expectFrames(play(5).left, (3 * QUANTA_PER_SECOND + FADE) * QUANTUM);
    expect(mixer.report()).toMatchObject({ gaps: 0, missing: 0 });
  });
});

test('another block begins at its own place, after this one has faded', () => {
  const { mixer, play } = setUp([sine(300)]);
  play(20);
  const tape = Tape.blank(700);
  record(tape, counting, QUANTA_PER_SECOND);
  mixer.load({ tapes: [tape], gains: [1], clock: Clock.at(700) });
  play(2 * FADE);
  expectFrames(play(5).left, (700 + FADE) * QUANTUM);
});

test('counts samples that are too loud', () => {
  const { mixer, play } = setUp([() => [0.6, 0.1]], { gains: [2] });
  play(FADE + 1);
  expect(mixer.report().clipped).toBeGreaterThanOrEqual(QUANTUM);
});

test('a tape keeps what was heard for long enough to jump back and repeat', () => {
  const tape = Tape.blank(0);
  record(tape, counting, TAPE_LENGTH + 5000);
  expect(tape.end - tape.start).toBe(TAPE_LENGTH);
  expect(TAPE_LENGTH - RESERVE).toBeGreaterThan(30 * QUANTA_PER_SECOND);
  const [left, right] = [new Float32Array(QUANTUM), new Float32Array(QUANTUM)];
  for (const quantum of [tape.start, tape.end - 1]) {
    tape.read(quantum, left, right);
    expectFrames(left, quantum * QUANTUM);
  }
});
