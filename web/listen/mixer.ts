import { crossfade, type Stereo } from './crossfade.ts';
import type { Clock, Tape } from './tape.ts';
import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';

/** Quanta that a crossfade takes: 16 ms. */
export const FADE = 6;

/** Quanta that have to be ready before sound begins after silence. */
const ENOUGH = Math.round(QUANTA_PER_SECOND / 4);

/** Quanta between two ticks of the clock, which let the engines go on. */
const TICK = Math.round(QUANTA_PER_SECOND / 4);

/** The versions of a block, ready to be played. */
export interface Deck {
  /** They all hold the same stretch of time. */
  tapes: Tape[];
  /** What each tape is multiplied with, to match their loudness. */
  gains: number[];
  clock: Clock;
}

/** What the listener wants to hear. */
export interface Wish {
  playing: boolean;
  /** Which tape of the deck. */
  tape: number;
  mono: boolean;
  /** A stretch that repeats, in quanta from the start of the block. */
  loop: { from: number; to: number } | undefined;
}

export interface MixerReport {
  /** Whether sound comes out. */
  sounding: boolean;
  /** Times that a tape ran out while playback went on by itself. */
  gaps: number;
  /** Quanta of silence in those gaps. */
  missing: number;
  /** The least number of quanta that were ready on every tape since the last report. */
  lowestReserve: number;
  /** Samples beyond full scale, which the browser cuts off. */
  clipped: number;
}

/** A place on a tape. */
interface Head {
  tape: number;
  quantum: number;
}

/**
 * Plays one tape of a deck at a time.
 *
 * Every change of what is heard is the same crossfade, between two places on tapes or between one
 * and silence: another version, a jump, the end of a loop, a pause, another block. A wish that
 * arrives during a crossfade waits until it is over, for at most 16 ms, and then only the last wish
 * counts. So there are never more than two sides, and never a step.
 */
export class Mixer {
  #deck: Deck | undefined;
  #nextDeck: Deck | undefined;
  #wish: Wish = { playing: false, tape: 0, mono: false, loop: undefined };
  #jump: number | undefined;
  /** What is heard, and what comes next on it. Nothing during silence. */
  #head: Head | undefined;
  /** Quanta that are left of the crossfade in `#faded`. */
  #fading = 0;
  readonly #faded = silence();
  readonly #incoming = silence();
  /** How far both channels are folded into one, from 0 to 1. */
  #fold = 0;
  #calls = 0;

  #inGap = false;
  #gaps = 0;
  #missing = 0;
  #lowestReserve = Infinity;
  #clipped = 0;

  /** Plays another deck, from where its clock stands, or nothing. */
  load(deck: Deck | undefined): void {
    this.#nextDeck = deck;
  }

  wish(wish: Wish): void {
    this.#wish = wish;
  }

  /** Goes to a place in the block. */
  jump(to: number): void {
    this.#jump = to;
  }

  /** Fills both channels with the next quantum. */
  process(left: Float32Array, right: Float32Array): void {
    if (this.#fading === 0) this.#decide();
    if (this.#fading > 0) {
      const from = (FADE - this.#fading) * QUANTUM;
      for (let i = 0; i < QUANTUM; i++) {
        left[i] = this.#faded.left[from + i] ?? 0;
        right[i] = this.#faded.right[from + i] ?? 0;
      }
      this.#fading--;
    } else if (this.#deck && this.#head) {
      this.#copy(this.#deck, this.#head, { left, right }, 0);
      this.#deck.clock.set(++this.#head.quantum);
    } else {
      left.fill(0);
      right.fill(0);
    }
    this.#finish(left, right);
    if (++this.#calls % TICK === 0) this.#deck?.clock.tick();
  }

  /** How playback goes. The measurement of the lowest reserve begins anew. */
  report(): MixerReport {
    const lowestReserve = this.#lowestReserve;
    this.#lowestReserve = Infinity;
    return {
      sounding: this.#head !== undefined,
      gaps: this.#gaps,
      missing: this.#missing,
      lowestReserve,
      clipped: this.#clipped,
    };
  }

  /** Compares what is heard with what is wanted, and begins a crossfade if they differ. */
  #decide(): void {
    if (this.#deck !== this.#nextDeck) {
      if (this.#head) {
        this.#fadeTo(undefined);
        return;
      }
      this.#deck = this.#nextDeck;
      this.#jump = undefined;
      this.#inGap = false;
    }
    if (!this.#deck) return;
    const { playing, tape, loop } = this.#wish;
    const { position } = this.#deck.clock;
    const isLoopOver = loop !== undefined && position >= loop.to;
    const quantum = this.#jump ?? (isLoopOver ? loop.from : position);
    const moves = quantum !== position;
    const reserve = this.#reserveFrom(this.#deck, quantum);

    if (!this.#head) {
      if (moves) this.#deck.clock.set(quantum);
      this.#jump = undefined;
      if (!playing || moves) this.#inGap = false;
      if (playing && reserve >= ENOUGH) {
        this.#inGap = false;
        this.#fadeTo({ tape, quantum });
      } else if (this.#inGap) this.#missing++;
      return;
    }

    this.#lowestReserve = Math.min(this.#lowestReserve, reserve);
    // One crossfade to get there, and one to leave again if there is no more.
    if (playing && reserve >= 2 * FADE) {
      if (moves || tape !== this.#head.tape) this.#fadeTo({ tape, quantum });
      this.#jump = undefined;
    } else {
      if (playing && !moves) {
        this.#inGap = true;
        this.#gaps++;
      }
      // A jump to where nothing is ready yet is carried out in silence, and waits there.
      this.#fadeTo(undefined);
    }
  }

  /** How many quanta every tape holds from here on. */
  #reserveFrom(deck: Deck, quantum: number): number {
    let reserve = Infinity;
    for (const tape of deck.tapes) {
      reserve = Math.min(reserve, quantum < tape.start ? 0 : tape.end - quantum);
    }
    return reserve;
  }

  /** Computes the whole crossfade from what is heard to somewhere else. */
  #fadeTo(next: Head | undefined): void {
    if (!this.#deck) return;
    const sides = [
      [this.#head, this.#faded],
      [next, this.#incoming],
    ] as const;
    for (const [head, side] of sides) {
      for (let i = 0; i < FADE; i++) {
        if (head) this.#copy(this.#deck, { ...head, quantum: head.quantum + i }, side, i * QUANTUM);
      }
      if (!head) {
        side.left.fill(0);
        side.right.fill(0);
      }
    }
    crossfade(this.#faded, this.#incoming, this.#wish.mono);
    this.#fading = FADE;
    const position = (next ?? this.#head)?.quantum;
    if (position !== undefined) this.#deck.clock.set(position + FADE);
    this.#head = next && { ...next, quantum: next.quantum + FADE };
  }

  #copy(deck: Deck, { tape, quantum }: Head, to: Stereo, at: number): void {
    deck.tapes[tape]?.read(quantum, to.left, to.right, at);
    const gain = deck.gains[tape] ?? 1;
    for (let i = at; i < at + QUANTUM; i++) {
      to.left[i] = gain * (to.left[i] ?? 0);
      to.right[i] = gain * (to.right[i] ?? 0);
    }
  }

  /** Folds to mono as far as it is wanted, and counts what is too loud. */
  #finish(left: Float32Array, right: Float32Array): void {
    const wanted = Number(this.#wish.mono);
    const step = 1 / (FADE * QUANTUM);
    for (let i = 0; i < QUANTUM; i++) {
      this.#fold += Math.max(-step, Math.min(step, wanted - this.#fold));
      const [l, r] = [left[i] ?? 0, right[i] ?? 0];
      const towardsRight = (this.#fold * (r - l)) / 2;
      left[i] = l + towardsRight;
      right[i] = r - towardsRight;
      if (Math.abs(left[i] ?? 0) > 1 || Math.abs(right[i] ?? 0) > 1) this.#clipped++;
    }
  }
}

function silence(): Stereo {
  return {
    left: new Float32Array(FADE * QUANTUM),
    right: new Float32Array(FADE * QUANTUM),
  };
}
