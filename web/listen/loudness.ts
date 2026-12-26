import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';

/** How loud a stretch of sound is. */
export interface Loudness {
  /** Integrated loudness in LUFS, or minus infinity if there is nothing to hear. */
  lufs: number;
  /** The largest sample. */
  peak: number;
}

/** What the versions are brought to, in LUFS: about the level that the engine plays at. */
const TARGET = -27;

/** The most that a sample may reach where loudness was measured. The rest is for later passages. */
const HIGHEST_PEAK = 10 ** (-3 / 20);

/** The two filters of ITU-R BS.1770 for 48 kHz: how a head lifts highs, and a cut below hearing. */
const HEAD = {
  b: [1.53512485958697, -2.69169618940638, 1.19839281085285],
  a: [-1.69065929318241, 0.73248077421585],
};
const LOW_CUT = { b: [1, -2, 1], a: [-1.99004745483398, 0.99007225036621] };

/** Quanta in a tenth of a second. The standard's windows of 400 ms begin that far apart. */
const HOP = 37.5;
const HOPS_PER_WINDOW = 4;

/** Measures loudness as ITU-R BS.1770 defines it. */
export class LoudnessMeter {
  readonly #filters = [0, 1].map(() => [new Biquad(HEAD), new Biquad(LOW_CUT)] as const);
  /** The power of every tenth of a second. */
  readonly #hops: number[] = [];
  #sum = 0;
  #quanta = 0;
  #peak = 0;

  /** Takes in a quantum: the left channel, then the right. */
  add(quantum: Float32Array): void {
    for (const [channel, [head, lowCut]] of this.#filters.entries()) {
      for (let i = 0; i < QUANTUM; i++) {
        const sample = quantum[channel * QUANTUM + i] ?? 0;
        this.#peak = Math.max(this.#peak, Math.abs(sample));
        this.#sum += lowCut.next(head.next(sample)) ** 2;
      }
    }
    // Hops of 37 and 38 quanta take turns.
    if (++this.#quanta >= Math.round((this.#hops.length + 1) * HOP)) {
      this.#hops.push(this.#sum / ((QUANTA_PER_SECOND * QUANTUM) / 10));
      this.#sum = 0;
    }
  }

  get loudness(): Loudness {
    const windows = this.#hops.slice(HOPS_PER_WINDOW - 1).map((_, first) => {
      return mean(this.#hops.slice(first, first + HOPS_PER_WINDOW));
    });
    const audible = windows.filter((power) => lufs(power) > -70);
    const loud = audible.filter((power) => lufs(power) > lufs(mean(audible)) - 10);
    return { lufs: lufs(mean(loud)), peak: this.#peak };
  }
}

/**
 * What to multiply every version with. Matched, all are as loud as each other. Otherwise all get
 * the same gain, which leaves the differences between them. No measured peak comes near full scale.
 */
export function gainsFor(measured: Loudness[], match: boolean): number[] {
  const heard = measured.filter(({ lufs }) => Number.isFinite(lufs));
  const wanted = (reference: number) => 10 ** ((TARGET - reference) / 20);
  const loudest = wanted(Math.max(...heard.map(({ lufs }) => lufs)));
  // A version in which nothing sounds is played as it is, in case something begins later.
  const gains = measured.map(({ lufs }) => {
    if (heard.length === 0) return 1;
    return match && Number.isFinite(lufs) ? wanted(lufs) : loudest;
  });
  const highest = Math.max(...measured.map(({ peak }, index) => peak * (gains[index] ?? 1)));
  const reduction = Math.min(1, HIGHEST_PEAK / highest);
  return gains.map((gain) => gain * reduction);
}

class Biquad {
  readonly #b: number[];
  readonly #a: number[];
  #first = 0;
  #second = 0;

  constructor({ b, a }: { b: number[]; a: number[] }) {
    this.#b = b;
    this.#a = a;
  }

  next(input: number): number {
    const [b0 = 0, b1 = 0, b2 = 0] = this.#b;
    const [a1 = 0, a2 = 0] = this.#a;
    const output = b0 * input + this.#first;
    this.#first = b1 * input - a1 * output + this.#second;
    this.#second = b2 * input - a2 * output;
    return output;
  }
}

function mean(values: number[]): number {
  return values.reduce((sum, value) => sum + value, 0) / values.length || 0;
}

function lufs(power: number): number {
  return 10 * Math.log10(power) - 0.691;
}
