import { readdirSync } from 'node:fs';
import { join } from 'node:path';

import { expect, ONE_BROWSER, test } from './test';

/** The page, its player, the Worker of the session, the engine and the licenses. */
const PUBLISHED = [
  'assets/index.css',
  'assets/index.js',
  'assets/player.js',
  'assets/soundscape_wasm_bg.wasm',
  'assets/worker.js',
  'index.html',
  'licenses.txt',
];

test('nothing but the page is published, and no development tool', ONE_BROWSER, () => {
  const folder = join(import.meta.dirname, '../dist');
  const files = readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map(({ parentPath, name }) => join(parentPath, name).slice(folder.length + 1))
    // Names in `assets` carry a digest of the content.
    .map((name) => name.replace(/-[\w-]{8}(?=\.\w+$)/, ''));
  expect(files.sort()).toEqual(PUBLISHED);
});
