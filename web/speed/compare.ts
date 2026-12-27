/**
 * `node web/speed/compare.ts BEFORE AFTER`: says whether the engine of one checkout is slower in
 * WebAssembly than that of another. See docs/working-on-the-sound.md.
 *
 * It counts processor time, which other programs change much less than the time on the clock, and
 * lets the builds take turns, so that a machine that gets warmer or busier slows both. Every run is
 * a process of its own: where the code happens to lie in memory is drawn again each time.
 */
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

import type { SoundElement } from '../audio/messages.ts';
import { Rendition, type EngineModule } from '../listen/engine.ts';
import type { Step } from '../listen/session.ts';
import { QUANTA_PER_SECOND, QUANTUM } from '../listen/time.ts';
import { change, isTooSlow, percent, type Times } from './change.ts';

const USAGE = 'Usage: node web/speed/compare.ts BEFORE AFTER [--rounds 10] [--most 2]';

const BUILDS = ['before', 'after'] as const satisfies (keyof Times)[];

/** The scene as it is, and all that is left to do when nothing can be heard. */
const CASES = ['Everyday', 'every element off'] as const;
type Case = (typeof CASES)[number];

/** Seconds of music until Node's compiler is done and the first notes play. */
const WARM_UP = 5;
const MEASURED = 60;

const OFF = { low: 0, high: 0 };
const LEVELS_OFF: Record<SoundElement, typeof OFF> = {
  noise: OFF,
  tunedNoise: OFF,
  drone: OFF,
  pads: OFF,
  bass: OFF,
  bells: OFF,
  leads: OFF,
  percussion: OFF,
};

async function main(): Promise<void> {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      rounds: { type: 'string', default: '10' },
      most: { type: 'string', default: '2' },
      measure: { type: 'string' },
    },
  });
  const [rounds, most] = [Number(values.rounds), Number(values.most)];
  const [before, after, ...others] = positionals.map((path) => resolve(path));
  if (values.measure !== undefined && before !== undefined) {
    console.log(await measure(before, values.measure as Case));
    return;
  }
  const isUsable = Number.isInteger(rounds) && rounds > 0 && Number.isFinite(most);
  if (before === undefined || after === undefined || others.length > 0 || !isUsable) {
    throw new Error(USAGE);
  }
  const checkouts = { before, after };
  for (const build of BUILDS) buildEngine(checkouts[build]);

  const times = new Map(CASES.map((name): [Case, Times] => [name, { before: [], after: [] }]));
  for (let round = 0; round < rounds; round++) {
    for (const [name, taken] of times) {
      for (const build of round % 2 === 0 ? BUILDS : BUILDS.toReversed()) {
        taken[build].push(measureApart(checkouts[build], name));
      }
    }
  }
  console.log(`\nMilliseconds of processor time per second of music, fastest of ${rounds} runs`);
  for (const [name, taken] of times) {
    const [was, is] = BUILDS.map((build) => Math.min(...taken[build]).toFixed(2));
    console.log(`${name.padEnd(18)} ${was} before, ${is} after: ${percent(change(taken))}`);
  }
  const slower = Array.from(times).filter(([, taken]) => isTooSlow(taken, most));
  console.log(
    slower.length > 0
      ? `Too slow: ${slower.map(([name]) => name).join(', ')}`
      : `Not slower by more than ${most}%`,
  );
  if (slower.length > 0) process.exitCode = 1;
}

/** Builds what is in the checkout now, so that no older build is measured. */
function buildEngine(checkout: string): void {
  // Another target folder would hold the build task of another checkout, which builds that one.
  const env = { ...process.env };
  delete env.CARGO_TARGET_DIR;
  execFileSync('cargo', ['xtask', 'wasm'], { cwd: checkout, env, stdio: 'inherit' });
}

/** The same as `measure`, in a process of its own. */
function measureApart(checkout: string, name: Case): number {
  const options = [import.meta.filename, '--measure', name, checkout];
  const time = Number(execFileSync(process.execPath, options, { encoding: 'utf8' }));
  if (!(time > 0)) throw new Error(`${checkout} cannot be measured`);
  return time;
}

/** Milliseconds of processor time that one second of music takes. */
async function measure(checkout: string, name: Case): Promise<number> {
  const folder = join(checkout, 'web/audio/wasm');
  const url = pathToFileURL(join(folder, 'soundscape_wasm.js')).href;
  const engine = (await import(url)) as EngineModule;
  engine.initSync({ module: readFileSync(join(folder, 'soundscape_wasm_bg.wasm')) });

  const steps = Object.entries(LEVELS_OFF).map(([element, range]): Step => {
    const level = { element: element as SoundElement, range };
    return { at: 0, command: { setControl: { level } } };
  });
  const music = new Rendition(engine, {
    id: name,
    name,
    build: checkout,
    scene: 'Everyday',
    seed: 9,
    start: 0,
    steps: name === 'Everyday' ? [] : steps,
  });
  const quantum = new Float32Array(2 * QUANTUM);
  const play = (seconds: number) => {
    for (let count = 0; count < seconds * QUANTA_PER_SECOND; count++) music.render(quantum);
  };
  play(WARM_UP);
  const start = process.cpuUsage();
  play(MEASURED);
  const { user, system } = process.cpuUsage(start);
  return (user + system) / 1000 / MEASURED;
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
});
