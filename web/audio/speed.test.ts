import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
import { initSync, LiveSession } from './wasm/soundscape_wasm';

const SECOND = 48_000;
const MINUTE = 60 * SECOND;
const CHUNK = 1024;

/**
 * How many times faster than playback the engine has to be. The design asks for 8 times on a
 * development machine slowed 4 times, so for 32 times without that. Half of it leaves room for a
 * slower machine in CI, and still catches an engine that has become several times slower.
 */
const ENOUGH = 16;

test('the engine is fast enough, also for the slowest seek', { timeout: 300_000 }, () => {
  initSync({ module: readFileSync(new URL('./wasm/soundscape_wasm_bg.wasm', import.meta.url)) });
  const visit = playOneMinute();
  const speed = 60 / fastest(() => playOneMinute().seconds);
  const seek = fastest(() => seekJustBefore(visit));
  console.log(`The engine plays ${speed.toFixed(1)} times as fast as it is heard.`);
  console.log(`The slowest seek takes ${seek.toFixed(2)} s.`);
  expect(speed).toBeGreaterThan(ENOUGH);
  expect(seek).toBeLessThan(60 / ENOUGH);
});

interface Visit {
  seconds: number;
  history: Uint8Array;
  /** The snapshots at the start and after a minute, by their number. */
  stored: Map<number, Uint8Array>;
}

/** Plays until the second snapshot is saved, with all the work that belongs to playback. */
function playOneMinute(): Visit {
  const session = new LiveSession(9, [], true, 'Everyday');
  session.execute({ setPaused: false });
  const stored = new Map<number, Uint8Array>();
  let history: Uint8Array = new Uint8Array();
  const chunk = new Float32Array(2 * CHUNK);
  const seconds = secondsFor(() => {
    while (session.time <= MINUTE) {
      session.render(chunk);
      while (session.work() !== 'done') continue;
      for (let save; (save = session.takeSave()); ) {
        if (save.snapshot) stored.set(save.position, save.snapshot);
        history = save.history;
      }
    }
  });
  session.free();
  expect(stored.size).toBe(2);
  return { seconds, history, stored };
}

/**
 * Seeks to just before the second snapshot. A later visit knows only what is in storage, so the
 * whole minute since the first one has to be played.
 */
function seekJustBefore({ history, stored }: Visit): number {
  const [first, last] = [...stored.keys()];
  const session = LiveSession.open(history, stored.get(last ?? NaN) ?? new Uint8Array());
  session.execute({ seek: { to: MINUTE - 1, hidden: false } });
  const loaded: number[] = [];
  const seconds = secondsFor(() => {
    for (let work; (work = session.work()) !== 'moved'; ) {
      if (work === 'done') throw new Error('the seek led nowhere');
      if (typeof work !== 'object') continue;
      loaded.push(work.load);
      session.supply(work.load, stored.get(work.load));
    }
  });
  session.free();
  expect(loaded).toEqual([first]);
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
