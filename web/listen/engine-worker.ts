import { Rendition, type EngineModule } from './engine.ts';
import { LoudnessMeter } from './loudness.ts';
import { Clock, RESERVE, Tape, TAPE_LENGTH } from './tape.ts';
import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';
import type { Order, WorkerMessage } from './worker-messages.ts';

declare const self: DedicatedWorkerGlobalScope;

function post(message: WorkerMessage): void {
  self.postMessage(message);
}

/** Plays one version for as long as the Worker lives, and keeps its tape ahead of the clock. */
async function play({ engine: url, version, alone, tape: memory, clock }: Order): Promise<void> {
  const engine = (await import(/* @vite-ignore */ url)) as EngineModule;
  await engine.default();
  const rendition = new Rendition(engine, version, alone);
  const tape = new Tape(memory);
  const began = performance.now();

  const first = version.start + tape.end;
  const all = first + TAPE_LENGTH;
  const skipped = new Float32Array(2 * QUANTUM);
  const tellProgress = () => {
    if (rendition.next % (5 * QUANTA_PER_SECOND) !== 0) return;
    post({ type: 'progress', done: rendition.next / all });
  };
  while (rendition.next < first) {
    rendition.render(skipped);
    tellProgress();
  }
  const meter = new LoudnessMeter();
  const render = (quantum: Float32Array) => {
    rendition.render(quantum);
  };
  while (rendition.next < all) {
    tape.append((quantum) => {
      render(quantum);
      meter.add(quantum);
    });
    tellProgress();
  }
  const seconds = (performance.now() - began) / 1000;
  const speed = all / QUANTA_PER_SECOND / seconds;
  post({ type: 'ready', loudness: meter.loudness, speed });

  const heard = new Clock(clock);
  for (;;) {
    heard.waitUntil(() => tape.end < heard.position + RESERVE);
    tape.append(render);
  }
}

self.onmessage = ({ data }: MessageEvent<Order>) => {
  play(data).catch((error: unknown) => {
    post({ type: 'failed', reason: error instanceof Error ? error.message : String(error) });
  });
};
