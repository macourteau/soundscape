import { appendFileSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import react from '@vitejs/plugin-react';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';

/** Published beside the page, because the licenses of what it is built from ask for it. */
const LICENSES = 'licenses.txt';

/** Vite lists the npm packages in the page. This adds the crates in the engine. */
const crateLicenses: Plugin = {
  name: 'crate-licenses',
  apply: 'build',
  writeBundle({ dir }) {
    if (dir === undefined) throw new Error('The build has no folder for the licenses.');
    appendFileSync(
      join(dir, LICENSES),
      readFileSync(join(import.meta.dirname, 'audio/wasm', LICENSES)),
    );
  },
};

// `--mode dev-page` builds the development pages for the browser tests. Only `dist` is published.
export default defineConfig(({ mode }) => ({
  // Relative paths, so that the page works under any path.
  base: './',
  plugins: [react(), crateLicenses],
  worker: { format: 'es' },
  build:
    mode === 'dev-page'
      ? {
          outDir: 'dist-dev',
          license: { fileName: LICENSES },
          rolldownOptions: { input: ['dev/index.html', 'scripted/index.html', 'index.html'] },
        }
      : { license: { fileName: LICENSES } },
  test: { include: ['{audio,src,scripted,listen,speed}/**/*.test.ts'] },
}));
