import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeAll, describe, expect, test } from 'vitest';
import { instrumentsOf } from '../src/music';
import { controlsFrom, ELEMENTS } from '../src/state/controls';
import { SCENES } from '../src/state/own-scenes';
import { linkTo, sceneFrom } from '../src/state/scene-link';
import type { Command, ControlChange, Update } from './messages';
import { initSync, LiveSession } from './wasm/soundscape_wasm';

const BLOCK = 128;
const BLOCKS_PER_SECOND = 48_000 / BLOCK;

/** Quieter than any 16-bit file can hold: 100 dB below full scale. */
const INAUDIBLE = 1e-5;

/** Every chord that sounds after 22 seconds is in the other key. The seek goes back to before it. */
const script = {
  seed: 7,
  blocks: 36 * BLOCKS_PER_SECOND,
  commands: [
    [0, { setPaused: false }],
    [2 * BLOCKS_PER_SECOND, { setControl: { tempo: 97_000 } }],
    [5 * BLOCKS_PER_SECOND, { setControl: { key: 9 } }],
    [8 * BLOCKS_PER_SECOND, { setControl: { brightness: 900 } }],
    [
      12 * BLOCKS_PER_SECOND,
      { setControl: { level: { element: 'drone', range: { low: 0, high: 0 } } } },
    ],
    [
      16 * BLOCKS_PER_SECOND,
      { setControl: { level: { element: 'drone', range: { low: 600, high: 600 } } } },
    ],
    [26 * BLOCKS_PER_SECOND, { seek: { to: 14 * 48_000, hidden: true } }],
    [30 * BLOCKS_PER_SECOND, { choose: 'keepCurrent' }],
  ] satisfies [number, Command][],
};

beforeAll(() => {
  const module = readFileSync(new URL('./wasm/soundscape_wasm_bg.wasm', import.meta.url));
  initSync({ module });
});

/** Plays the script in this process. Samples alternate between left and right. */
function playInWasm(): { audio: Float32Array; updates: Update[] } {
  const session = new LiveSession(script.seed, [], false);
  const audio = new Float32Array(script.blocks * BLOCK * 2);
  const block = new Float32Array(BLOCK * 2);
  for (let index = 0; index < script.blocks; index++) {
    for (const [at, command] of script.commands) if (at === index) session.execute(command);
    while (session.work() !== 'done') continue;
    session.render(block);
    for (let i = 0; i < BLOCK; i++) {
      audio[2 * (index * BLOCK + i)] = block[i] ?? NaN;
      audio[2 * (index * BLOCK + i) + 1] = block[BLOCK + i] ?? NaN;
    }
  }
  return { audio, updates: session.takeUpdates() };
}

/** Plays the script in a native program. */
function playNatively(): { audio: Float32Array; updates: Update[] } {
  const folder = mkdtempSync(join(tmpdir(), 'soundscape-'));
  try {
    const file = join(folder, 'audio.f32');
    const run = ['run', '--quiet', '--package', 'soundscape-session', '--example', 'reference'];
    const updates = execFileSync('cargo', [...run, '--', file], {
      input: JSON.stringify(script),
      maxBuffer: 1e8,
    });
    return {
      audio: new Float32Array(new Uint8Array(readFileSync(file)).buffer),
      updates: JSON.parse(updates.toString()) as Update[],
    };
  } finally {
    rmSync(folder, { recursive: true });
  }
}

test('the browser build plays the same session as the native one', { timeout: 120_000 }, () => {
  const native = playNatively();
  const wasm = playInWasm();

  expect(wasm.updates).toEqual(native.updates);
  const notes = wasm.updates.filter(
    (update) => typeof update === 'object' && 'event' in update && 'noteOn' in update.event.event,
  );
  expect(notes.length).toBeGreaterThan(2);
  const inKey = expect.objectContaining({ key: 9 }) as unknown;
  const harmony = { time: expect.any(Number) as number, event: { harmony: inKey } };
  expect(wasm.updates).toContainEqual({ event: harmony });
  expect(wasm.updates).toContainEqual({ cut: expect.any(Number) as number });

  expect(wasm.audio.length).toBe(native.audio.length);
  let loudest = 0;
  let difference = 0;
  native.audio.forEach((sample, index) => {
    loudest = Math.max(loudest, Math.abs(sample));
    difference = Math.max(difference, Math.abs(sample - (wasm.audio[index] ?? NaN)));
  });
  expect(loudest).toBeGreaterThan(0.02);
  expect(difference).toBeLessThan(INAUDIBLE);
});

test.each(SCENES)('the engine has the scene %s that the page offers', (name) => {
  const session = new LiveSession(1, [], false);
  const block = new Float32Array(BLOCK * 2);
  const play = () => {
    while (session.work() !== 'done') continue;
    session.render(block);
  };
  play();
  session.execute({ changeScene: { name } });
  play();
  // A new timeline is in Everyday already, and says so at its start.
  expect(session.takeUpdates()).toContainEqual({
    scene: expect.objectContaining({ name }) as unknown,
  });
});

test.each(SCENES)('a link to the scene %s sets the engine to the same values', (name) => {
  const controlsAfter = (command: Command) => {
    const session = new LiveSession(1, [], false);
    session.execute({ setControl: { tempo: 99_000 } });
    session.execute(command);
    while (session.work() !== 'done') continue;
    session.render(new Float32Array(BLOCK * 2));
    const updates = session.takeUpdates();
    return controlsFrom(
      updates.flatMap((update) => {
        return typeof update === 'object' && 'controls' in update ? update.controls : [];
      }),
    );
  };
  const controls = controlsAfter({ changeScene: { name } });
  const scene = sceneFrom(linkTo(controls));

  expect(controls.tempo).not.toBe(99_000);
  expect(scene && controlsAfter({ changeScene: scene })).toEqual(controls);
});

test.each(ELEMENTS)('the engine has the instruments that the page offers for %s', (element) => {
  const allowed = instrumentsOf(element);
  const session = new LiveSession(1, [], false);
  expect(() => {
    session.execute({ setControl: { instruments: { element, allowed } } });
  }).not.toThrow();
});

describe('an invalid command is refused with a reason', () => {
  test.each([
    [{ setControl: { tempo: 1000 } }, /tempo must be from/],
    [{ setControl: { brightness: 1001 } }, /amount must be from/],
    [{ setControl: { level: { element: 'drone', range: { low: 5, high: 4 } } } }, /low end/],
    [{ setControl: { instruments: { element: 'bells', allowed: ['slowOrgan'] } } }, /cannot use/],
    [{ setControl: { volume: 1 } }, /volume/],
    [{ changeScene: { name: 'Nowhere' } }, /scene/],
  ])('%j', (command, reason) => {
    const session = new LiveSession(1, [], false);
    expect(() => {
      session.execute(command as Command);
    }).toThrow(reason);
  });
});

test('settings of another build are taken over as far as this one knows them', () => {
  const settings = [{ tempo: 90_000 }, { warmth: 3 }, { tempo: 5 }] as ControlChange[];
  const session = new LiveSession(1, settings, true);
  expect(session.takeSave()?.settings).toContainEqual({ tempo: 90_000 });
});

test('a chunk must hold whole blocks', () => {
  expect(() => {
    new LiveSession(1, [], false).render(new Float32Array(BLOCK));
  }).toThrow(/whole number of blocks/);
});
