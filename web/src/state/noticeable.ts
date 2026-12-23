import type { SoundElement } from '../../audio/messages';
import { ELEMENTS } from './controls';
import type { LevelCurve } from './levels';
import type { Score } from './score';

/** How much elements that sound all the time draw attention, at full level. */
const STEADY: Partial<Record<SoundElement, number>> = {
  tunedNoise: 0.6,
  noise: 0.55,
  pads: 0.5,
  bass: 0.5,
  drone: 0.3,
};

/** The same for elements with separate events, and the seconds for which one is remembered. */
const EVENTS: Partial<Record<SoundElement, { weight: number; memory: number }>> = {
  leads: { weight: 1.7, memory: 70 },
  bells: { weight: 1.5, memory: 50 },
  percussion: { weight: 1, memory: 20 },
};

/** The elements that can be heard, from the most noticeable recent sound to the least. */
export function mostNoticeable(score: Score, levels: LevelCurve, seconds: number): SoundElement[] {
  const weight = (element: SoundElement) => {
    const level = levels(element, seconds);
    const events = EVENTS[element];
    if (!events) return (STEADY[element] ?? 0) * level;
    const last = score.notes[element].findLast(({ start }) => start <= seconds);
    const age = last ? seconds - (last.end ?? seconds) : Infinity;
    return events.weight * level * Math.exp(-Math.max(0, age) / events.memory);
  };
  return ELEMENTS.map((element) => ({ element, weight: weight(element) }))
    .filter(({ weight }) => weight > 0.01)
    .sort((a, b) => b.weight - a.weight)
    .map(({ element }) => element);
}
