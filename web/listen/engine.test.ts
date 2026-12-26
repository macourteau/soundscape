import { readFileSync } from 'node:fs';

import { beforeAll, describe, expect, test } from 'vitest';

import * as engine from '../audio/wasm/soundscape_wasm.js';
import { rehearse, Rendition, type EngineModule } from './engine.ts';
import { parseSession, type Version } from './session.ts';
import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';

beforeAll(() => {
  const module = readFileSync(new URL('../audio/wasm/soundscape_wasm_bg.wasm', import.meta.url));
  engine.initSync({ module });
});

/** A version as a session describes it. */
function version(block: object, own: object = {}): Version {
  const versions = [{ id: 'one', ...own }];
  const json = { id: 'test', title: 'Test', build: 'main', ...block, versions };
  const parsed = parseSession({ title: 'Test', blocks: [json] }).blocks[0]?.versions[0];
  if (!parsed) throw new Error('no version');
  return parsed;
}

/** Renders the first seconds. Every quantum holds the left channel, then the right. */
function render(rendition: Rendition, seconds: number): Float32Array {
  const sound = new Float32Array(seconds * QUANTA_PER_SECOND * 2 * QUANTUM);
  for (let from = 0; from < sound.length; from += 2 * QUANTUM) {
    rendition.render(sound.subarray(from, from + 2 * QUANTUM));
  }
  return sound;
}

const power = (sound: Float32Array) => sound.reduce((sum, x) => sum + x * x, 0) / sound.length;

test('begins in its scene, as a session that has always been in it', () => {
  const settings = { tempo: 76_000 };
  const pulse = render(new Rendition(engine, version({ scene: 'pulse' })), 6);
  expect(pulse).not.toEqual(render(new Rendition(engine, version({ scene: 'everyday' })), 6));
  // Pulse has this tempo from the first note, so setting it changes nothing.
  const same = version({ scene: 'pulse', changes: [{ set: settings }] });
  expect(render(new Rendition(engine, same), 6)).toEqual(pulse);
});

test('a change takes effect at its time', () => {
  const plain = render(new Rendition(engine, version({})), 4);
  const changes = [
    { at: '2', set: { level: { element: 'noise', range: { low: 1000, high: 1000 } } } },
  ];
  const changed = render(new Rendition(engine, version({ changes })), 4);
  const first = plain.findIndex((x, i) => x !== changed[i]);
  expect(Math.floor(first / (2 * QUANTUM))).toBeGreaterThanOrEqual(2 * QUANTA_PER_SECOND);
  expect(first).toBeLessThan(2.1 * QUANTA_PER_SECOND * 2 * QUANTUM);
});

test('an element alone leaves the others inaudible', () => {
  const only = (element: string) => ({
    changes: ['noise', 'tunedNoise', 'drone', 'pads', 'bass', 'bells', 'leads']
      .filter((other) => other !== element)
      .map((other) => ({ set: { level: { element: other, range: { low: 0, high: 0 } } } })),
  });
  const noise = version({ element: 'noise' });
  const mix = power(render(new Rendition(engine, noise), 8));
  const alone = power(render(new Rendition(engine, noise, 'noise'), 8));
  const truly = power(render(new Rendition(engine, version(only('noise'))), 8));
  expect(alone).toBeLessThan(mix);
  expect(Math.abs(10 * Math.log10(alone / truly))).toBeLessThan(0.1);
});

describe('a rehearsal', () => {
  test('passes what the build can play, including buttons that need music', () => {
    const changes = [
      { at: '5:00', press: 'moveOn' },
      { at: '6:00', scene: 'glass' },
    ];
    expect(() => {
      rehearse(engine, version({ changes }));
    }).not.toThrow();
  });

  test.each([
    [{ scene: 'nowhere' }, /scene/],
    [{ changes: [{ at: '9:00', set: { tempo: 5 } }] }, /tempo must be from/],
    [
      {
        element: 'bells',
        changes: [{ set: { instruments: { element: 'bells', allowed: ['round'] } } }],
      },
      /cannot use/,
    ],
  ])('refuses %j', (block, reason) => {
    expect(() => {
      rehearse(engine, version(block));
    }).toThrow(reason);
  });

  test('says what the interface of a build lacks', () => {
    class LiveSession {
      execute() {
        return undefined;
      }
    }
    const other = { ...engine, LiveSession } as unknown as EngineModule;
    expect(() => {
      rehearse(other, version({}));
    }).toThrow(/interface .* no LiveSession.render, LiveSession.takeUpdates, LiveSession.free/);
    expect(() => {
      rehearse({} as EngineModule, version({}));
    }).toThrow(/no LiveSession/);
  });
});
