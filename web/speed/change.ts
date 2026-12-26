/** Times of the same work, by the build that did it. */
export interface Times {
  before: number[];
  after: number[];
}

/**
 * How much longer the later build takes, as a share of the earlier one. Whatever else the machine
 * does only makes a run longer, so the fastest ones come closest to the truth.
 */
export function change({ before, after }: Times): number {
  return Math.min(...after) / Math.min(...before) - 1;
}

/** Whether the later build takes more than some percent longer. */
export function isTooSlow(times: Times, most: number): boolean {
  // Without times the change is not a number, and nothing is proved.
  return !(100 * change(times) <= most);
}

export function percent(share: number): string {
  const value = (100 * share).toFixed(1);
  return `${share < 0 ? '' : '+'}${value}%`;
}
