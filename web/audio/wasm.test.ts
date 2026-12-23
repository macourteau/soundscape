import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeAll, describe, expect, test } from 'vitest';
import type { Command, Update } from './messages';
import { initSync, LiveSession } from './wasm/soundscape_wasm';

const BLOCK = 128;
const BLOCKS_PER_SECOND = 48_000 / BLOCK;

/** Quieter than any 16-bit file can hold: 100 dB below full scale. */
const INAUDIBLE = 1e-5;

const script = {
  seed: 7,
  blocks: 50 * BLOCKS_PER_SECOND,
  commands: [
    [5 * BLOCKS_PER_SECOND, { setControl: { tempo: 97_000 } }],
    [20 * BLOCKS_PER_SECOND, { setControl: { key: 9 } }],
    [30 * BLOCKS_PER_SECOND, { setControl: { brightness: 900 } }],
    [
      40 * BLOCKS_PER_SECOND,
      { setControl: { level: { element: 'drone', range: { low: 0, high: 0 } } } },
    ],
    [
      45 * BLOCKS_PER_SECOND,
      { setControl: { level: { element: 'drone', range: { low: 600, high: 600 } } } },
    ],
  ] satisfies [number, Command][],
};

beforeAll(() => {
  const module = readFileSync(new URL('./wasm/soundscape_wasm_bg.wasm', import.meta.url));
  initSync({ module });
});

/** Plays the script in this process. Samples alternate between left and right. */
function playInWasm(): { audio: Float32Array; updates: Update[] } {
  const session = new LiveSession(script.seed);
  const audio = new Float32Array(script.blocks * BLOCK * 2);
  const block = new Float32Array(BLOCK * 2);
  for (let index = 0; index < script.blocks; index++) {
    for (const [at, command] of script.commands) if (at === index) session.execute(command);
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
  expect(wasm.updates.filter(({ event }) => 'noteOn' in event.event).length).toBeGreaterThan(2);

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

describe('an invalid command is refused with a reason', () => {
  test.each([
    [{ setControl: { tempo: 1000 } }, /tempo must be from/],
    [{ setControl: { brightness: 1001 } }, /amount must be from/],
    [{ setControl: { level: { element: 'drone', range: { low: 5, high: 4 } } } }, /low end/],
    [{ setControl: { instruments: { element: 'bells', allowed: ['slowOrgan'] } } }, /cannot use/],
    [{ setControl: { volume: 1 } }, /volume/],
  ])('%j', (command, reason) => {
    const session = new LiveSession(1);
    expect(() => {
      session.execute(command as Command);
    }).toThrow(reason);
  });
});

test('a chunk must hold whole blocks', () => {
  expect(() => {
    new LiveSession(1).render(new Float32Array(BLOCK));
  }).toThrow(/whole number of blocks/);
});
