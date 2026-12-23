import { defineConfig } from 'vitest/config';

// `--mode dev-page` builds the development page for the browser tests. Only `dist` is published.
export default defineConfig(({ mode }) => ({
  // Relative paths, so that the page works under any path.
  base: './',
  worker: { format: 'es' },
  build:
    mode === 'dev-page'
      ? { outDir: 'dist-dev', rolldownOptions: { input: 'dev/index.html' } }
      : {},
  test: { include: ['audio/**/*.test.ts'] },
}));
