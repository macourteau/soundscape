import { chordHue, chordName, semitonesAbove } from '../music';
import type { InstrumentId, Mode, SoundElement, TimedEvent } from '../../audio/messages';
import { SAMPLE_RATE } from '../session/sound';
import { ELEMENTS } from './controls';

/** What the events of a timeline amount to, for drawing and describing. Times are in seconds. */
export interface Score {
  chords: ChordChange[];
  notes: Record<SoundElement, ScoreNote[]>;
  instruments: Record<SoundElement, InstrumentChange[]>;
}

export interface ChordChange {
  start: number;
  name: string;
  hue: number;
  key: number;
  mode: Mode;
}

export interface ScoreNote {
  start: number;
  /** Unknown while nothing says when the note is released. */
  end: number | undefined;
  pitch: number;
  /** The colour of the chord it started in. */
  hue: number;
  /** How far the note is above the root, in semitones without octaves. */
  interval: number;
}

export interface InstrumentChange {
  start: number;
  instrument: InstrumentId;
}

export function scoreOf(events: TimedEvent[]): Score {
  const score: Score = { chords: [], notes: perElement(), instruments: perElement() };
  const sounding = new Map<number, ScoreNote>();
  let root = 0;
  for (const { time, event } of events) {
    const start = time / SAMPLE_RATE;
    if ('harmony' in event) {
      const { chord, key, mode } = event.harmony;
      root = chord.root;
      const change = { start, name: chordName(chord), hue: chordHue(event.harmony), key, mode };
      if (!isSameHarmony(score.chords.at(-1), change)) score.chords.push(change);
    } else if ('noteOn' in event) {
      const { id, element, pitch } = event.noteOn;
      const hue = score.chords.at(-1)?.hue ?? 0;
      const interval = semitonesAbove(root, pitch);
      const note: ScoreNote = { start, end: undefined, pitch, hue, interval };
      score.notes[element].push(note);
      sounding.set(id, note);
    } else if ('noteOff' in event) {
      const note = sounding.get(event.noteOff.id);
      if (note) note.end = start;
      sounding.delete(event.noteOff.id);
    } else if ('instrument' in event) {
      const { element, instrument } = event.instrument;
      score.instruments[element].push({ start, instrument });
    }
  }
  return score;
}

/** The last of these changes that has happened at a moment. */
export function lastAt<T extends { start: number }>(
  changes: readonly T[],
  seconds: number,
): T | undefined {
  return changes.findLast(({ start }) => start <= seconds);
}

/** The harmony is planned again when a control changes, often with the same result. */
function isSameHarmony(a: ChordChange | undefined, b: ChordChange): boolean {
  return a?.name === b.name && a.key === b.key && a.mode === b.mode;
}

function perElement<T>(): Record<SoundElement, T[]> {
  return Object.fromEntries(ELEMENTS.map((element) => [element, []])) as unknown as Record<
    SoundElement,
    T[]
  >;
}
