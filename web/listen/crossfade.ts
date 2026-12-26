/** Both channels of a short piece of sound. */
export interface Stereo {
  left: Float32Array;
  right: Float32Array;
}

/**
 * The least correlation that is made up for. Two sides closer to being each other's opposite cancel
 * in the middle, and raising what is left would bring up the differences between them.
 */
const LEAST_CORRELATION = -0.5;

/**
 * Turns `from` into a crossfade from it to `to`.
 *
 * Between equal sounds, gains that add up to 1 keep the level, and between unrelated ones, gains
 * whose squares do. Versions of the same music are anywhere between the two. So this measures what
 * the two sides have in common during these very samples, and corrects the first kind of gains by
 * what the sum would lose. The power then goes straight from that of one side to that of the other.
 *
 * `mono` says that the channels are added up afterwards, so that it is their sum that counts.
 */
export function crossfade(from: Stereo, to: Stereo, mono: boolean): void {
  let before = 0;
  let after = 0;
  let common = 0;
  const { length } = from.left;
  for (let i = 0; i < length; i++) {
    const [fromLeft, fromRight] = [from.left[i] ?? 0, from.right[i] ?? 0];
    const [toLeft, toRight] = [to.left[i] ?? 0, to.right[i] ?? 0];
    if (mono) {
      before += (fromLeft + fromRight) ** 2;
      after += (toLeft + toRight) ** 2;
      common += (fromLeft + fromRight) * (toLeft + toRight);
    } else {
      before += fromLeft ** 2 + fromRight ** 2;
      after += toLeft ** 2 + toRight ** 2;
      common += fromLeft * toLeft + fromRight * toRight;
    }
  }
  common = Math.max(common, LEAST_CORRELATION * Math.sqrt(before * after));

  for (let i = 0; i < length; i++) {
    // Starts and ends level, so that the gains have no corner.
    const rise = Math.sin(((i + 0.5) / length) * (Math.PI / 2)) ** 2;
    const fall = 1 - rise;
    const wanted = fall * before + rise * after;
    const plain = fall ** 2 * before + rise ** 2 * after + 2 * fall * rise * common;
    const correction = plain > 0 ? Math.sqrt(wanted / plain) : 1;
    from.left[i] = correction * (fall * (from.left[i] ?? 0) + rise * (to.left[i] ?? 0));
    from.right[i] = correction * (fall * (from.right[i] ?? 0) + rise * (to.right[i] ?? 0));
  }
}
