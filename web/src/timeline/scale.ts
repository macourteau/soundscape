/** Seconds of planned notes that are shown ahead of the present. */
export const AHEAD = 15;

/** The timeline never shows less than this many seconds, and never more than an hour. */
const SHORTEST = 600;
export const LONGEST = 3600;

/** Larger values make the recent past less wide compared to the old. */
const EVENNESS = 20;
const ROOT = Math.sqrt(EVENNESS);

/**
 * Where moments are on the page. Recent time is wide and old time narrow, and a part of fixed width
 * after `present` shows the next seconds.
 */
export class TimeScale {
  /** The latest moment that was heard, at `width`. */
  readonly present: number;
  /** Width of the past, in pixels. */
  readonly width: number;
  readonly #ahead: number;
  readonly #stretch: number;

  constructor(start: number, present: number, width: number, ahead: number) {
    this.present = present;
    this.width = width;
    this.#ahead = ahead;
    const shown = Math.min(Math.max(present - start, SHORTEST), LONGEST);
    this.#stretch = width / (Math.sqrt(EVENNESS + shown) - ROOT);
  }

  /** The place of a moment, in pixels from the left edge. */
  x(time: number): number {
    const age = this.present - time;
    if (age < 0) return this.width - (age / AHEAD) * this.#ahead;
    return this.width - (Math.sqrt(EVENNESS + age) - ROOT) * this.#stretch;
  }

  /** The moment at a place. */
  time(x: number): number {
    if (x > this.width) return this.present + ((x - this.width) / this.#ahead) * AHEAD;
    return this.present + EVENNESS - ((this.width - x) / this.#stretch + ROOT) ** 2;
  }
}
