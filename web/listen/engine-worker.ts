import { Rendition, type EngineModule } from './engine.ts';
import { LoudnessMeter } from './loudness.ts';
import { Clock, RESERVE, Tape, TAPE_LENGTH } from './tape.ts';
import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';
import type { Order, WorkerMessage } from './worker-messages.ts';

declare const self: DedicatedWorkerGlobalScope;

function post(message: WorkerMessage): void {
  self.postMessage(message);
}

/** Quanta over which loudness is measured. A minute is too short: some differences come later. */
const MEASURED = 180 * QUANTA_PER_SECOND;

/** Plays one version for as long as the Worker lives, and keeps its tape ahead of the clock. */
async function play(order: Order): Promise<void> {
  const { engine: url, version, alone, measure, tape: memory, clock } = order;
  const engine = (await import(/* @vite-ignore */ url)) as EngineModule;
  await engine.default();
  const tape = new Tape(memory);
  const began = performance.now();

  const first = version.start + tape.end;
  const all = first + (measure ? MEASURED : TAPE_LENGTH);
  const begin = (from: number, tell: (done: number) => void) => {
    const rendition = new Rendition(engine, version, alone);
    const skipped = new Float32Array(2 * QUANTUM);
    while (rendition.next < from) {
      rendition.render(skipped);
      tell(rendition.next);
    }
    return rendition;
  };
  const tellProgress = (done: number) => {
    if (done % (5 * QUANTA_PER_SECOND) === 0) post({ type: 'progress', done: done / all });
  };

  let rendition = begin(first, tellProgress);
  const meter = new LoudnessMeter();
  const past = new Float32Array(2 * QUANTUM);
  while (rendition.next < all) {
    const fill = (quantum: Float32Array) => {
      rendition.render(quantum);
      meter.add(quantum);
    };
    if (rendition.next < first + TAPE_LENGTH) tape.append(fill);
    else fill(past);
    tellProgress(rendition.next);
  }
  const seconds = (performance.now() - began) / 1000;
  const speed = all / QUANTA_PER_SECOND / seconds;
  post({ type: 'ready', loudness: meter.loudness, speed });

  if (measure) {
    // It is past the end of the tape. Another one catches up while the tape is played.
    rendition.free();
    rendition = begin(first + TAPE_LENGTH, () => undefined);
  }
  const heard = new Clock(clock);
  for (;;) {
    heard.waitUntil(() => tape.end < heard.position + RESERVE);
    tape.append((quantum) => {
      rendition.render(quantum);
    });
  }
}

self.onmessage = ({ data }: MessageEvent<Order>) => {
  play(data).catch((error: unknown) => {
    post({ type: 'failed', reason: error instanceof Error ? error.message : String(error) });
  });
};
