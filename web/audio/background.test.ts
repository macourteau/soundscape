import { expect, test } from 'vitest';
import { runInBackground } from './background';

// That live audio gets its turn between slices depends on the browser: see e2e/playback.spec.ts.

/** Counts the steps taken until `step` ends the work, and for a while after that. */
async function countSteps(step: (count: number, stop: () => void) => boolean): Promise<number> {
  let count = 0;
  const stop = runInBackground(() => step(++count, stop));
  await new Promise((resolve) => setTimeout(resolve, 100));
  return count;
}

/** Work that takes about a millisecond. */
function work(): void {
  const end = performance.now() + 1;
  while (performance.now() < end) continue;
}

test('runs over several slices until the work is done', async () => {
  const steps = await countSteps((count) => {
    work();
    return count < 20;
  });
  expect(steps).toBe(20);
});

test('takes no further slice once it is stopped', async () => {
  const steps = await countSteps((count, stop) => {
    work();
    if (count === 20) stop();
    return true;
  });
  expect(steps).toBeGreaterThanOrEqual(20);
  expect(steps).toBeLessThan(26);
});
