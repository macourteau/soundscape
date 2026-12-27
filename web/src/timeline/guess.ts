import { instrumentsOf, MODES, semitonesAbove } from '../music';
import type { Chord, Levels, SoundElement, TimedEvent } from '../../audio/messages';
import { SAMPLE_RATE } from '../session/sound';
import { type Controls, ELEMENTS } from '../state/controls';
import { ease, lerp } from './shapes';

/** Music that some controls could lead to. */
export interface Guess {
  events: TimedEvent[];
  levels: Levels[];
}

interface GuessedNote {
  element: SoundElement;
  start: number;
  end: number;
  pitch: number;
  /** Tells notes apart that start together. */
  voice?: number;
}

/** Seconds from one chord to the next. */
const CHORD = 40;

/** Seconds that a level takes to wander from one place in its range to another. */
const WANDER = 90;

/** Fifths above the key note that a chord can stand on. */
const ROOTS = [0, 1, -1, 2];

/** How bells and leads play: chances and lengths in seconds, and pitches. */
const FIGURES = [
  { element: 'bells', every: 9, chance: 0.8, notes: 3, length: 2.4, low: 65, high: 93 },
  { element: 'leads', every: 34, chance: 1.3, notes: 4, length: 2, low: 58, high: 82 },
] as const;

/**
 * Makes up the music between two moments, in seconds.
 *
 * It only looks like what the engine plays, and shows what the controls do before any sound exists.
 * The same controls always give the same picture, because everything is a hash of its place in time.
 */
export function guessMusic(controls: Controls, from: number, to: number): Guess {
  const notes = [
    ...heldNotes(controls, to),
    ...bassNotes(controls, to),
    ...figures(controls, to),
  ].filter(({ element, start }) => {
    return controls.level[element].high > 0 && start >= from && start < to;
  });

  const events: TimedEvent[] = [
    ...(from === 0 ? firstInstruments(controls) : []),
    ...chords(controls, from, to),
    ...notes.flatMap(noteEvents),
  ];
  events.sort((a, b) => a.time - b.time);
  return { events, levels: levels(controls, from, to) };
}

function firstInstruments({ instruments }: Controls): TimedEvent[] {
  return ELEMENTS.flatMap((element) => {
    const allowed = instruments[element];
    const instrument = instrumentsOf(element).find((instrument) => allowed.includes(instrument));
    return instrument
      ? [{ time: 0, event: { instrument: { element, instrument, gradual: false } } }]
      : [];
  });
}

function chords(controls: Controls, from: number, to: number): TimedEvent[] {
  const events: TimedEvent[] = [];
  for (let index = Math.ceil(from / CHORD); index * CHORD < to; index++) {
    const { key, mode } = controls;
    const time = index * CHORD * SAMPLE_RATE;
    const [chord, next] = [chordAt(index, controls), chordAt(index + 1, controls)];
    const chordEnds = time + CHORD * SAMPLE_RATE;
    const nextEnds = chordEnds + CHORD * SAMPLE_RATE;
    events.push({ time, event: { harmony: { key, mode, chord, chordEnds, next, nextEnds } } });
  }
  return events;
}

/** Noise, the drone, and pads of which one voice moves with each chord. */
function heldNotes(controls: Controls, to: number): GuessedNote[] {
  const notes: GuessedNote[] = [
    { element: 'noise', start: 0, end: Infinity, pitch: 60 },
    { element: 'tunedNoise', start: 0, end: Infinity, pitch: 60 },
  ];
  for (let index = 0; index * CHORD < to; index++) {
    const start = index * CHORD;
    const end = start + CHORD;
    const { root, tones } = chordAt(index, controls);
    const upper = index % 5 === 4 ? 12 : 7;
    notes.push({ element: 'drone', start, end, pitch: 48 + root });
    notes.push({ element: 'drone', start, end, pitch: 48 + root + upper, voice: 1 });
    // At the start every voice comes in, and leaves when its turn comes.
    const voices = index === 0 ? [0, 1, 2, 3] : [index % 4];
    for (const voice of voices) {
      const tone = tones[(voice + index) % tones.length] ?? root;
      const pitch = 50 + 6 * voice + semitonesAbove(50 + 6 * voice, tone) / 2;
      const chords = index === 0 && voice > 0 ? voice : 4;
      notes.push({ element: 'pads', start, end: start + chords * CHORD - 2, pitch, voice });
    }
  }
  return notes;
}

function bassNotes(controls: Controls, to: number): GuessedNote[] {
  const isPlucked = controls.bassStyle === 'plucked';
  const step = (60_000 / controls.tempo) * (isPlucked ? 1.5 : 4);
  const notes: GuessedNote[] = [];
  for (let index = 0; index * step < to; index++) {
    if (index % 5 === 3) continue;
    const start = index * step;
    const { root } = chordAt(Math.floor(start / CHORD), controls);
    const pitch = 33 + semitonesAbove(33, root) + (index % 5 === 2 ? 7 : 0);
    const end = start + step * (isPlucked ? 0.6 : 0.94);
    notes.push({ element: 'bass', start, end, pitch });
  }
  return notes;
}

function figures({ eventfulness }: Controls, to: number): GuessedNote[] {
  const played: GuessedNote[] = [];
  for (const { element, every, chance, notes, length, low, high } of FIGURES) {
    for (let index = 0; index * every < to; index++) {
      if (hash(index, element) >= (eventfulness / 1000) * chance) continue;
      const first = (index + hash(index, `${element} start`) / 2) * every;
      const count = 1 + Math.floor(hash(index, `${element} count`) * notes);
      for (let note = 0; note < count; note++) {
        const start = first + note * length;
        const pitch = Math.round(lerp(low, high, hash(index * notes + note, `${element} pitch`)));
        played.push({ element, start, end: start + length * 0.95, pitch });
      }
    }
  }
  return played;
}

function noteEvents({ element, start, end, pitch, voice = 0 }: GuessedNote): TimedEvent[] {
  const time = Math.round(start * SAMPLE_RATE);
  const id = (time * ELEMENTS.length + ELEMENTS.indexOf(element)) * 4 + voice;
  const on = { time, event: { noteOn: { id, element, pitch, velocity: 80 } } };
  if (end === Infinity) return [on];
  return [on, { time: Math.round(end * SAMPLE_RATE), event: { noteOff: { element, id } } }];
}

function levels({ level }: Controls, from: number, to: number): Levels[] {
  return Array.from({ length: Math.max(0, Math.ceil(to) - Math.ceil(from)) }, (_, index) => {
    const second = Math.ceil(from) + index;
    const now = ELEMENTS.map((element) => {
      const { low, high } = level[element];
      return Math.round(lerp(low, high, wander(element, second)));
    });
    return { time: second * SAMPLE_RATE, levels: now };
  });
}

/** A chord of four notes from the scale. */
function chordAt(index: number, { key, mode }: Controls): Chord {
  const choice = index < 3 ? 0 : Math.floor(hash(Math.floor(index / 3), 'root') * ROOTS.length);
  const scale = scaleOf(key, mode);
  const degree = Math.max(0, scale.indexOf(semitonesAbove(0, key + 7 * (ROOTS[choice] ?? 0))));
  const steps = index % 3 === 1 ? [0, 4, 6, 1] : [0, 2, 4, 6];
  const tones = steps.flatMap((step) => scale[(degree + step) % scale.length] ?? []);
  return { root: scale[degree] ?? key, tones };
}

/** The notes of a scale from the key note up. Each darker mode reaches one fifth further down. */
function scaleOf(key: number, mode: Controls['mode']): number[] {
  const lowest = -MODES.indexOf(mode);
  const steps = Array.from({ length: 7 }, (_, index) => semitonesAbove(0, 7 * (lowest + index)));
  return steps.sort((a, b) => a - b).map((step) => (key + step) % 12);
}

/** Where a level is within its range, from 0 to 1. */
function wander(element: SoundElement, seconds: number): number {
  const slot = Math.floor(seconds / WANDER);
  const part = ease(seconds / WANDER - slot);
  return lerp(hash(slot, element), hash(slot + 1, element), part);
}

/** A number from 0 to 1 that depends on nothing but its arguments. */
function hash(index: number, purpose: string): number {
  let bits = Math.imul(index + 1, 0x9e37_79b1);
  for (const letter of purpose) bits = Math.imul(bits ^ letter.charCodeAt(0), 0x0100_0193);
  bits = Math.imul(bits ^ (bits >>> 13), 0x4be9_8135);
  bits ^= bits >>> 16;
  return (bits >>> 0) / 2 ** 32;
}
