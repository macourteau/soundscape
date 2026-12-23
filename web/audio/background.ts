/** Longest time a slice may take, in milliseconds. Live audio waits for at most this long. */
const SLICE_MS = 5;

/**
 * Runs work in short slices until `step` returns false, and lets waiting messages in between.
 *
 * Each step should take well under a millisecond. The slices are driven by messages, not by timers
 * or by playback, so they go on while the tab is hidden and while playback is paused.
 *
 * Returns a function that stops the work.
 */
export function runInBackground(step: () => boolean): () => void {
  const { port1: wake, port2: woken } = new MessageChannel();
  let running = true;
  const stop = () => {
    running = false;
    woken.close();
  };
  woken.onmessage = () => {
    const end = performance.now() + SLICE_MS;
    while (running && performance.now() < end) {
      if (!step()) stop();
    }
    if (running) wake.postMessage(null);
  };
  wake.postMessage(null);
  return stop;
}
