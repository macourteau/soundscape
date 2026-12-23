import type { Levels, SoundElement } from '../../audio/messages';
import { SAMPLE_RATE } from '../session/sound';
import { ELEMENTS } from './controls';

/** The level of an element at a moment in seconds, from 0 to 1. */
export type LevelCurve = (element: SoundElement, seconds: number) => number;

/** Reads levels that were recorded once a second. Where there are none, `otherwise` answers. */
export function levelCurve(
  levels: readonly Levels[],
  otherwise: (element: SoundElement) => number,
): LevelCurve {
  return (element, seconds) => {
    const time = seconds * SAMPLE_RATE;
    const next = firstAfter(levels, time);
    const [a, b] = [levels[next - 1] ?? levels[next], levels[next] ?? levels[next - 1]];
    if (!a || !b) return otherwise(element);
    const index = ELEMENTS.indexOf(element);
    const [from, to] = [a.levels[index] ?? 0, b.levels[index] ?? 0];
    const part = b.time > a.time ? Math.max(0, (time - a.time) / (b.time - a.time)) : 0;
    return (from + (to - from) * part) / 1000;
  };
}

/** Index of the first entry after a moment. */
function firstAfter(levels: readonly Levels[], time: number): number {
  let [low, high] = [0, levels.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if ((levels[middle]?.time ?? Infinity) <= time) low = middle + 1;
    else high = middle;
  }
  return low;
}
