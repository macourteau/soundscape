import { runInBackground } from '../audio/background';
import { loadEngineBuild } from '../audio/engine-build';
import { serveSession } from '../audio/session-host';
import { LiveSession } from '../audio/wasm/soundscape_wasm';
import type { LoadProgress, LoadRequest } from './messages';

declare const self: DedicatedWorkerGlobalScope;

serveSession(self);

const SAMPLE_RATE = 48_000;
const REPORT_EVERY_MS = 250;

let stop: (() => void) | undefined;
let renderedFrames = 0;

self.addEventListener('message', ({ data }: MessageEvent<LoadRequest | { type: 'other' }>) => {
  if (data.type !== 'load') return;
  if (data.on) void startLoad();
  else stop?.();
});

/** Renders a second session silently, as a seek does, and as fast as spare time allows. */
async function startLoad(): Promise<void> {
  await loadEngineBuild();
  const session = new LiveSession(1, [], false);
  const chunk = new Float32Array(2 * 128);
  let reported = performance.now();
  stop?.();
  stop = runInBackground(() => {
    session.render(chunk);
    session.takeUpdates();
    renderedFrames += chunk.length / 2;
    if (performance.now() - reported > REPORT_EVERY_MS) {
      reported = performance.now();
      const progress: LoadProgress = {
        type: 'loadProgress',
        seconds: renderedFrames / SAMPLE_RATE,
      };
      self.postMessage(progress);
    }
    return true;
  });
}
