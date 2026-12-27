import type { ControlChange, InstrumentId, Mode, SoundElement } from '../../audio/messages';
import { SAMPLE_RATE } from '../session/sound';
import { type Controls, ELEMENTS } from './controls';
import { lastAt, type Score } from './score';
import type { TimedChange } from './timeline';

/** What can be heard at one moment, as far as words and colours tell it. */
export interface Moment {
  /** The colour of the chord. */
  hue: number;
  key: number;
  mode: Mode;
  instruments: Record<SoundElement, InstrumentId | undefined>;
  /** Whether the harmony has yet to reach the key or the mode that the listener picked. */
  keyIsComing: boolean;
  modeIsComing: boolean;
}

export function momentAt(
  score: Score,
  changes: TimedChange[],
  controls: Controls,
  seconds: number,
): Moment | undefined {
  const chord = lastAt(score.chords, seconds) ?? score.chords[0];
  if (!chord) return undefined;
  const { hue, key, mode } = chord;

  // The key and the mode may wander, so being elsewhere only counts until they arrived once.
  const isComing = (name: 'key' | 'mode') => {
    if (chord[name] === controls[name]) return false;
    const picked = changes.findLast(({ change }) => valueOf(change, name) === controls[name]);
    if (!picked) return false;
    const since = picked.time / SAMPLE_RATE;
    const visited = score.chords.filter(({ start }) => start >= since && start <= seconds);
    return !visited.some((visit) => visit[name] === controls[name]);
  };
  const instruments = Object.fromEntries(
    ELEMENTS.map((element) => [element, lastAt(score.instruments[element], seconds)?.instrument]),
  ) as Moment['instruments'];
  return {
    hue,
    key,
    mode,
    instruments,
    keyIsComing: isComing('key'),
    modeIsComing: isComing('mode'),
  };
}

function valueOf(
  change: ControlChange,
  name: 'key' | 'mode',
): Controls['key' | 'mode'] | undefined {
  if (name === 'key') return 'key' in change ? change.key : undefined;
  return 'mode' in change ? change.mode : undefined;
}

export function isSameMoment(a: Moment | undefined, b: Moment | undefined): boolean {
  if (!a || !b) return a === b;
  return (
    a.hue === b.hue &&
    a.key === b.key &&
    a.mode === b.mode &&
    a.keyIsComing === b.keyIsComing &&
    a.modeIsComing === b.modeIsComing &&
    ELEMENTS.every((element) => a.instruments[element] === b.instruments[element])
  );
}
