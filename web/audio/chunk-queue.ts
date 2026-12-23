/** What the player reports about playback. */
export interface PlayerReport {
  /** Frames played since the start, or dropped by a replacement. */
  playedFrames: number;
  /** Times the player ran out of audio. */
  gaps: number;
  /** Frames of silence in those gaps. */
  missingFrames: number;
  /** Frames ready to be played. */
  reserveFrames: number;
  /** The smallest reserve since the last report. */
  lowestReserveFrames: number;
}

/**
 * Finished audio waiting to be played.
 *
 * A chunk holds all samples of its left channel, then all of its right.
 */
export class ChunkQueue {
  readonly #chunks: Float32Array<ArrayBuffer>[] = [];
  readonly #recycle: (chunk: Float32Array<ArrayBuffer>) => void;
  /** Frames already played of the first chunk. */
  #offset = 0;
  #reserve = 0;
  #lowestReserve = Infinity;
  #played = 0;
  #gaps = 0;
  #missing = 0;
  /** Whether audio ever arrived. Silence before that is not a gap. */
  #started = false;
  #inGap = false;

  /** `recycle` receives every chunk once it is used up. */
  constructor(recycle: (chunk: Float32Array<ArrayBuffer>) => void) {
    this.#recycle = recycle;
  }

  /** Whether playback has begun, so that there is something to report. */
  get started(): boolean {
    return this.#started;
  }

  push(chunk: Float32Array<ArrayBuffer>): void {
    this.#chunks.push(chunk);
    this.#reserve += chunk.length / 2;
    this.#started = true;
  }

  /** Drops what has not been played yet and plays these chunks instead. */
  replace(chunks: Float32Array<ArrayBuffer>[]): void {
    this.#played += this.#reserve;
    this.#reserve = 0;
    this.#offset = 0;
    this.#chunks.length = 0;
    for (const chunk of chunks) this.push(chunk);
  }

  /** Fills both channels, with silence where no audio is ready. Returns whether a gap began. */
  read(left: Float32Array, right: Float32Array): boolean {
    let done = 0;
    for (;;) {
      const chunk = this.#chunks[0];
      if (!chunk || done === left.length) break;
      const frames = chunk.length / 2;
      const count = Math.min(frames - this.#offset, left.length - done);
      const from = this.#offset;
      left.set(chunk.subarray(from, from + count), done);
      right.set(chunk.subarray(frames + from, frames + from + count), done);
      done += count;
      this.#offset += count;
      if (this.#offset === frames) {
        this.#offset = 0;
        this.#chunks.shift();
        this.#recycle(chunk);
      }
    }
    left.fill(0, done);
    right.fill(0, done);

    this.#played += done;
    this.#reserve -= done;
    if (!this.#started) return false;
    this.#lowestReserve = Math.min(this.#lowestReserve, this.#reserve);
    const missing = left.length - done;
    const gapBegins = missing > 0 && !this.#inGap;
    this.#missing += missing;
    if (gapBegins) this.#gaps++;
    this.#inGap = missing > 0;
    return gapBegins;
  }

  /** The state of playback. Starts a new measurement of the lowest reserve. */
  report(): PlayerReport {
    const lowest = Math.min(this.#lowestReserve, this.#reserve);
    this.#lowestReserve = Infinity;
    return {
      playedFrames: this.#played,
      gaps: this.#gaps,
      missingFrames: this.#missing,
      reserveFrames: this.#reserve,
      lowestReserveFrames: lowest,
    };
  }
}
