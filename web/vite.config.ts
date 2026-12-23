import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

// `--mode dev-page` builds the development pages for the browser tests. Only `dist` is published.
export default defineConfig(({ mode }) => ({
  // Relative paths, so that the page works under any path.
  base: './',
  plugins: [react()],
  worker: { format: 'es' },
  build:
    mode === 'dev-page'
      ? { outDir: 'dist-dev', rolldownOptions: { input: ['dev/index.html', 'scripted/index.html', 'index.html'] } }
      : {},
  test: { include: ['{audio,src,scripted}/**/*.test.ts'] },
}));
