import { gainsFor, type Loudness } from './loudness.ts';
import type { DeckMemory } from './mixer-messages.ts';
import { VIEWS, type ServedBlock, type View } from './session.ts';
import { Clock, Tape } from './tape.ts';
import type { Order, WorkerMessage } from './worker-messages.ts';

/** The ways in which a block can be heard. */
export function viewsOf({ element }: ServedBlock): readonly View[] {
  return element ? VIEWS : ['mix'];
}

/** Which tape of a block holds a version. */
export function tapeOf(block: ServedBlock, version: number, view: View): number {
  const views = viewsOf(block);
  return version * views.length + Math.max(0, views.indexOf(view));
}

/** A version that cannot be played, by its place in the block, and why. */
export class VersionError extends Error {
  readonly version: number;

  constructor(version: number, reason: string) {
    super(reason);
    this.version = version;
  }
}

/** All versions of a block, each played by a Worker of its own for as long as this is open. */
export class PreparedBlock {
  readonly block: ServedBlock;
  readonly clock: Clock;
  /** Resolves with the gains of the tapes once all are full. Rejects with a `VersionError`. */
  readonly ready: Promise<number[]>;
  readonly tapes: Tape[] = [];
  readonly #workers: Worker[] = [];
  readonly #progress: number[] = [];
  readonly #speeds: number[] = [];

  /** Starts with this quantum of the block. The gains are measured unless they are known. */
  constructor(block: ServedBlock, first: number, gains?: number[]) {
    this.block = block;
    this.clock = Clock.at(first);
    const measured = block.versions.flatMap((_, version) => {
      return viewsOf(block).map((view) => this.#start(version, view, first, !gains));
    });
    this.ready = Promise.all(measured).then((all) => gains ?? gainsFor(all, block.matchLoudness));
    // Whoever opens the block hears of a failure. Until then nobody needs to.
    this.ready.catch((error: unknown) => {
      console.warn(`Block ${block.id} cannot be prepared:`, error);
    });
  }

  /** How much is computed of what has to be ready before the first sound, from 0 to 1. */
  get progress(): number {
    return Math.min(...this.#progress);
  }

  /** How many times faster than it plays the slowest engine has computed. */
  get speed(): number {
    return Math.min(...this.#speeds);
  }

  /** What the mixer needs to play it. */
  deck(gains: number[]): DeckMemory {
    return { tapes: this.tapes.map(({ memory }) => memory), gains, clock: this.clock.memory };
  }

  /** Whether every version still holds this quantum, or is about to compute it. */
  reaches(quantum: number): boolean {
    return this.tapes.every((tape) => quantum >= tape.start);
  }

  close(): void {
    for (const worker of this.#workers) worker.terminate();
  }

  #start(version: number, view: View, first: number, measure: boolean): Promise<Loudness> {
    const { block, clock } = this;
    const served = block.versions[version];
    if (!served) throw new Error(`there is no version ${version}`);
    const tape = Tape.blank(first);
    const index = this.tapes.push(tape) - 1;
    this.#progress.push(0);
    const worker = new Worker(new URL('./engine-worker.ts', import.meta.url), { type: 'module' });
    this.#workers.push(worker);
    const order: Order = {
      engine: new URL(`/engines/${served.engine}/soundscape_wasm.js`, location.href).href,
      version: served,
      alone: view === 'alone' ? block.element : undefined,
      measure,
      tape: tape.memory,
      clock: clock.memory,
    };
    return new Promise((resolve, reject) => {
      worker.onmessage = ({ data }: MessageEvent<WorkerMessage>) => {
        switch (data.type) {
          case 'progress':
            this.#progress[index] = data.done;
            break;
          case 'ready':
            this.#progress[index] = 1;
            this.#speeds.push(data.speed);
            resolve(data.loudness);
            break;
          case 'failed':
            reject(new VersionError(version, data.reason));
            break;
        }
      };
      worker.onerror = ({ message }) => {
        reject(new VersionError(version, message || 'its Worker did not start'));
      };
      worker.postMessage(order);
    });
  }
}
