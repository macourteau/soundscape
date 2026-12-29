import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { afterEach, beforeEach, expect, test } from 'vitest';

import { holdsEngine, keepEngine } from './engine-folder.ts';

const FILES = ['soundscape_wasm.js', 'soundscape_wasm_bg.wasm'];

let folder: string;
let built: string;
let kept: string;

beforeEach(() => {
  folder = mkdtempSync(join(tmpdir(), 'engine-folder-'));
  built = join(folder, 'built');
  kept = join(folder, 'kept');
  mkdirSync(built);
  for (const file of FILES) writeFileSync(join(built, file), `built ${file}`);
});

afterEach(() => {
  rmSync(folder, { recursive: true });
});

test('keeps an engine whole', () => {
  expect(holdsEngine(kept)).toBe(false);
  keepEngine(built, kept);
  expect(holdsEngine(kept)).toBe(true);
  for (const file of FILES) expect(readFileSync(join(kept, file), 'utf8')).toBe(`built ${file}`);
});

test.each([[FILES], [['soundscape_wasm.js']], [['soundscape_wasm_bg.wasm']]])(
  'keeps an engine again after a cleaner deleted %j and left the folder',
  (deleted) => {
    keepEngine(built, kept);
    for (const file of deleted) rmSync(join(kept, file));
    expect(holdsEngine(kept)).toBe(false);
    keepEngine(built, kept);
    expect(holdsEngine(kept)).toBe(true);
  },
);
