import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';

/** Places in the ring. */
const RING = 60 * QUANTA_PER_SECOND;

/** Quanta that can be read from a tape. The place after them may be written to at any moment. */
export const TAPE_LENGTH = RING - 1;

/** Quanta that are ready ahead of what is heard, so that playback survives a busy computer. */
export const RESERVE = 20 * QUANTA_PER_SECOND;

/** The memory of a tape, for handing it to another thread. */
export interface TapeMemory {
  samples: SharedArrayBuffer;
  /** Holds one whole number: the quantum after the last one on the tape. */
  end: SharedArrayBuffer;
  /** The quantum that the tape began with. */
  first: number;
}

/**
 * The sound of one version around the position of playback, in a ring of shared memory. One thread
 * writes it while others read. Positions are quanta from the start of the block, the same on all
 * tapes of a block: that alone keeps versions in step.
 */
export class Tape {
  readonly memory: TapeMemory;
  readonly #samples: Float32Array<SharedArrayBuffer>;
  readonly #end: Int32Array<SharedArrayBuffer>;

  static blank(first: number): Tape {
    const { BYTES_PER_ELEMENT } = Float32Array;
    const end = new SharedArrayBuffer(Int32Array.BYTES_PER_ELEMENT);
    new Int32Array(end)[0] = first;
    const samples = new SharedArrayBuffer(RING * 2 * QUANTUM * BYTES_PER_ELEMENT);
    return new Tape({ samples, end, first });
  }

  constructor(memory: TapeMemory) {
    this.memory = memory;
    this.#samples = new Float32Array(memory.samples);
    this.#end = new Int32Array(memory.end);
  }

  /** The quantum after the last one on the tape. */
  get end(): number {
    return Atomics.load(this.#end, 0);
  }

  /** The first quantum that is still on the tape. */
  get start(): number {
    return Math.max(this.memory.first, this.end - TAPE_LENGTH);
  }

  /** Adds a quantum. `fill` receives the place for it: the left channel, then the right. */
  append(fill: (quantum: Float32Array) => void): void {
    const { end } = this;
    const from = this.#placeOf(end);
    fill(this.#samples.subarray(from, from + 2 * QUANTUM));
    Atomics.store(this.#end, 0, end + 1);
  }

  /** Copies a quantum that is on the tape to one place in both channels. */
  read(quantum: number, left: Float32Array, right: Float32Array, at = 0): void {
    const from = this.#placeOf(quantum);
    // Without views of the memory, which would be garbage in the thread that plays.
    for (let i = 0; i < QUANTUM; i++) {
      left[at + i] = this.#samples[from + i] ?? 0;
      right[at + i] = this.#samples[from + QUANTUM + i] ?? 0;
    }
  }

  #placeOf(quantum: number): number {
    return (quantum % RING) * 2 * QUANTUM;
  }
}

/** Where playback is, in shared memory. The mixer moves it, and the engines wait for it. */
export class Clock {
  readonly memory: SharedArrayBuffer;
  readonly #values: Int32Array<SharedArrayBuffer>;

  static at(position: number): Clock {
    const memory = new SharedArrayBuffer(2 * Int32Array.BYTES_PER_ELEMENT);
    const clock = new Clock(memory);
    clock.set(position);
    return clock;
  }

  constructor(memory: SharedArrayBuffer) {
    this.memory = memory;
    this.#values = new Int32Array(memory);
  }

  /** The quantum that is played next, from the start of the block. */
  get position(): number {
    return Atomics.load(this.#values, 0);
  }

  set(position: number): void {
    Atomics.store(this.#values, 0, position);
  }

  /** Wakes the threads that wait. */
  tick(): void {
    Atomics.add(this.#values, 1, 1);
    Atomics.notify(this.#values, 1);
  }

  /** Blocks this thread until there is work, looking again at every tick. */
  waitUntil(hasWork: () => boolean): void {
    for (;;) {
      const ticks = Atomics.load(this.#values, 1);
      if (hasWork()) return;
      Atomics.wait(this.#values, 1, ticks);
    }
  }
}
