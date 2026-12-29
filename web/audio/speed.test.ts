import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
import { initSync, LiveSession } from './wasm/soundscape_wasm';

const SECOND = 48_000;
const MINUTE = 60 * SECOND;
const CHUNK = 1024;

/**
 * How many times faster than playback the engine has to be. The design asks for 8 times on a
 * development machine slowed 4 times, so for 32 times without that. The machines of CI are little
 * more than half as fast. Other tests at the same time would slow the engine down, so
 * `npm test` runs this one after them.
 */
const ENOUGH = process.env.CI ? 16 : 32;

test('the engine is fast enough, also for the slowest seek', { timeout: 300_000 }, () => {
  initSync({ module: readFileSync(new URL('./wasm/soundscape_wasm_bg.wasm', import.meta.url)) });
  const { history } = playOneMinute();
  const speed = 60 / fastest(() => playOneMinute().seconds);
  const opening = fastest(() => open(history).seconds);
  const seek = fastest(() => seekSlowly(history));
  console.log(`The engine plays ${speed.toFixed(1)} times as fast as it is heard.`);
  console.log(`A saved timeline is ready after ${opening.toFixed(2)} s.`);
  console.log(`The slowest seek takes ${seek.toFixed(2)} s.`);
  expect(speed).toBeGreaterThan(ENOUGH);
  expect(opening).toBeLessThan(20 / ENOUGH);
  expect(seek).toBeLessThan(50 / ENOUGH);
});

/** With this seed, the long echo repeats a phrase in the first minute, still at this moment. */
const SEED = 13;
const LATE = 47 * SECOND;

/** Plays until the first minute is saved, with all the work that belongs to playback. */
function playOneMinute(): { seconds: number; history: Uint8Array } {
  const session = new LiveSession(SEED, [], true, 'Everyday');
  session.execute({ setPaused: false });
  let history: Uint8Array = new Uint8Array();
  const chunk = new Float32Array(2 * CHUNK);
  const seconds = secondsFor(() => {
    while (session.time <= MINUTE) {
      session.render(chunk);
      while (session.work() !== 'done') continue;
      for (let save; (save = session.takeSave());) history = save.history;
    }
  });
  session.free();
  return { seconds, history };
}

function open(history: Uint8Array): { seconds: number; session: LiveSession } {
  let session: LiveSession | undefined;
  const seconds = secondsFor(() => {
    session = LiveSession.open(history);
    while (session.work() !== 'moved') continue;
  });
  if (!session) throw new Error('there is no session');
  return { seconds, session };
}

/** Seeks to the end of the repeats. For those, everything since the beginning has to be played. */
function seekSlowly(history: Uint8Array): number {
  const { session } = open(history);
  let steps = 0;
  const seconds = secondsFor(() => {
    session.execute({ seek: { to: LATE, hidden: false } });
    while (session.work() !== 'moved') steps++;
  });
  session.free();
  expect(steps).toBeGreaterThan(LATE / 128 - 1);
  return seconds;
}

/** The shortest of a few times. Whatever else the machine does only makes them longer. */
function fastest(measure: () => number): number {
  return Math.min(...[1, 2, 3].map(measure));
}

function secondsFor(run: () => void): number {
  const start = performance.now();
  run();
  return (performance.now() - start) / 1000;
}
