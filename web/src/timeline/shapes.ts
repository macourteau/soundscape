import type { SoundElement } from '../../audio/messages';
import type { LevelCurve } from '../state/levels';
import type { Score, ScoreNote } from '../state/score';
import { clamp, type Row, type Rows } from './layout';
import type { Palette } from './palette';

/** A sound as a shape on the timeline. */
export interface Shape {
  element: SoundElement;
  path: Path2D;
  fill: string | CanvasGradient;
  /** How it is filled: lines for noise, and layers that show through for pads. */
  style: 'solid' | 'layered' | 'finelyHatched' | 'hatched';
}

/** Where moments are, on the timeline or on a small picture of a part of it. */
export interface Scale {
  x(time: number): number;
  time(x: number): number;
}

/** What to draw, and where. */
export interface Picture {
  score: Score;
  levels: LevelCurve;
  rows: Rows;
  scale: Scale;
  /** From 0 to this many pixels. */
  width: number;
  /** When the sound began or, if that is forgotten, the first moment that is known. */
  start: number;
  palette: Palette;
}

/** Below this level a sound is not drawn. */
const FAINTEST = 0.02;

/** Seconds that a colour takes to turn into the next one. */
const COLOUR_CHANGE = 22;

/** Seconds over which the sound begins. */
const BEGINNING = 40;

/** Seconds that a bell is drawn for. It rings on long after its note is released. */
const RINGING = 16;

/** Seconds that a held note takes to swell, to begin to leave, and to fade after its release. */
const HOLDING = {
  drone: { swell: 10, leaving: 2, fade: 8 },
  pads: { swell: 45, leaving: 14, fade: 8 },
};

/** Lead notes closer than this are drawn as one line. */
const PHRASE_GAP = 1.5;

/** The pitches that fill the row of an element, from bottom to top. */
const RANGES: Partial<Record<SoundElement, readonly [number, number]>> = {
  pads: [50, 76],
  bass: [31, 55],
  bells: [62, 96],
  leads: [55, 84],
};

/** The rows of the drone: place in the row, thickness, and the interval that is played there. */
const DRONE_ROOT = { place: 0.2, thickness: 0.2 };
const DRONE_FIFTH = { place: -0.2, thickness: 0.09 };
const DRONE_OCTAVE = { place: -0.4, thickness: 0.05 };

export function shapesOf(picture: Picture, context: CanvasRenderingContext2D): Shape[] {
  const harmony = harmonyGradient(picture, context);
  return [
    ...noise(picture, 'noise', picture.palette.ink),
    ...noise(picture, 'tunedNoise', harmony),
    ...drone(picture, harmony),
    ...pads(picture, harmony),
    ...bass(picture),
    ...bells(picture),
    ...leads(picture),
    ...percussion(picture),
  ];
}

/** A band as wide as the level of an element that never pauses. */
function noise(picture: Picture, element: 'noise' | 'tunedNoise', fill: Shape['fill']): Shape[] {
  const row = picture.rows[element];
  const style = element === 'noise' ? 'finelyHatched' : 'hatched';
  return picture.score.notes[element]
    .filter((note) => isInView(picture, note))
    .map((note) => {
      const thickness = (time: number) =>
        row.height * 0.52 * picture.levels(element, time) * beginning(picture, time);
      const path = ribbon(picture, note.start, note.end ?? Infinity, () => row.middle, thickness);
      return { element, path, fill, style };
    });
}

function drone(picture: Picture, fill: Shape['fill']): Shape[] {
  const row = picture.rows.drone;
  const notes = picture.score.notes.drone;
  return notes
    .filter((note) => isInView(picture, note, HOLDING.drone.fade))
    .map((note) => {
      const { place, thickness } = droneVoice(note, notes);
      const width = (time: number) =>
        row.height * thickness * picture.levels('drone', time) * presence('drone', note, time);
      const middle = row.middle + row.height * place;
      const end = (note.end ?? Infinity) + HOLDING.drone.fade;
      const path = ribbon(picture, note.start, end, () => middle, width);
      return { element: 'drone', path, fill, style: 'solid' };
    });
}

function droneVoice(note: ScoreNote, notes: ScoreNote[]): typeof DRONE_ROOT {
  if (note.interval === 7) return DRONE_FIFTH;
  const hasRootBelow = notes.some(
    ({ pitch, start, end = Infinity }) =>
      pitch === note.pitch - 12 && start <= note.start && end > note.start,
  );
  return hasRootBelow ? DRONE_OCTAVE : DRONE_ROOT;
}

function pads(picture: Picture, fill: Shape['fill']): Shape[] {
  const row = picture.rows.pads;
  return picture.score.notes.pads
    .filter((note) => isInView(picture, note, HOLDING.pads.fade))
    .map((note) => {
      const middle = pitchHeight('pads', row, note.pitch);
      const thickness = (time: number) =>
        row.height * 0.29 * picture.levels('pads', time) * presence('pads', note, time);
      const end = (note.end ?? Infinity) + HOLDING.pads.fade;
      const path = ribbon(picture, note.start, end, () => middle, thickness);
      return { element: 'pads', path, fill, style: 'layered' };
    });
}

/** From 0 to 1: a held note swells, and fades out around its release. */
function presence(
  element: keyof typeof HOLDING,
  { start, end = Infinity }: ScoreNote,
  time: number,
): number {
  const { swell, leaving, fade } = HOLDING[element];
  return Math.min(ease((time - start) / swell), ease((end + fade - time) / (leaving + fade)));
}

function bass(picture: Picture): Shape[] {
  return struck(picture, 'bass', 0, (note, row, level) => {
    const x = picture.scale.x(note.start);
    const end = Math.max(picture.scale.x(endOf(note)), x + 1.4);
    const isShort = endOf(note) - note.start < 1;
    const height = row.height * 0.2 * level + 0.4;
    return swell(x, end, pitchHeight('bass', row, note.pitch), height, isShort ? 0.18 : 0.35);
  });
}

function bells(picture: Picture): Shape[] {
  return struck(picture, 'bells', RINGING, (note, row, level) => {
    const x = picture.scale.x(note.start);
    const end = Math.max(picture.scale.x(Math.max(endOf(note), note.start + RINGING)), x + 3);
    const height = row.height * 0.17 * level + 0.6;
    return swell(x, end, pitchHeight('bells', row, note.pitch), height, 0.045);
  });
}

function percussion(picture: Picture): Shape[] {
  const shapes = struck(picture, 'percussion', 0, (note, row, level) => {
    const x = picture.scale.x(note.start);
    const middle = row.top + row.height * (note.pitch % 2 === 0 ? 0.6 : 0.35);
    return swell(x - 1, x + 4, middle, row.height * 0.2 * level, 0.3);
  });
  return shapes.map((shape) => ({ ...shape, fill: picture.palette.ink }));
}

/** One shape for each note of an element that plays separate notes. */
function struck(
  picture: Picture,
  element: SoundElement,
  ringing: number,
  draw: (note: ScoreNote, row: Row, level: number) => Path2D,
): Shape[] {
  return picture.score.notes[element]
    .filter((note) => isInView(picture, note, ringing))
    .flatMap((note) => {
      const level = picture.levels(element, note.start);
      if (level <= FAINTEST) return [];
      const path = draw(note, picture.rows[element], level);
      return [{ element, path, fill: hue(picture, note), style: 'solid' as const }];
    });
}

/** Each phrase of the leads is one line through its notes. */
function leads(picture: Picture): Shape[] {
  const row = picture.rows.leads;
  return phrases(picture.score.notes.leads).flatMap((phrase): Shape[] => {
    const [first, last] = [phrase[0], phrase.at(-1)];
    if (!first || !last) return [];
    const { start } = first;
    const end = endOf(last);
    if (!isInView(picture, { ...first, end })) return [];
    const level = picture.levels('leads', start);
    if (level <= FAINTEST) return [];
    const thickness = (time: number) => {
      const ends = Math.min((time - start) / 0.8, (end - time) / 2.5, 1);
      return row.height * 0.12 * level * ease(ends) + 0.3;
    };
    const path = ribbon(picture, start, end, (time) => melody(phrase, row, time), thickness, 1.5);
    return [{ element: 'leads', path, fill: hue(picture, first), style: 'solid' }];
  });
}

function phrases(notes: ScoreNote[]): ScoreNote[][] {
  const found: ScoreNote[][] = [];
  for (const note of notes) {
    const phrase = found.at(-1);
    const previous = phrase?.at(-1);
    if (phrase && previous && note.start - endOf(previous) < PHRASE_GAP) phrase.push(note);
    else found.push([note]);
  }
  return found;
}

/** The height of the line at a moment. It leaves each note halfway through it for the next. */
function melody(phrase: ScoreNote[], row: Row, time: number): number {
  const centre = (note: ScoreNote) => (note.start + endOf(note)) / 2;
  const next = phrase.findIndex((note) => centre(note) > time);
  const to = phrase[next] ?? phrase.at(-1);
  const from = phrase[next - 1] ?? to;
  if (!from || !to) return row.middle;
  const part = to === from ? 0 : ease((time - centre(from)) / (centre(to) - centre(from)));
  const [a, b] = [from, to].map(({ pitch }) => pitchHeight('leads', row, pitch));
  return lerp(a ?? 0, b ?? 0, part);
}

function hue(picture: Picture, note: ScoreNote): string {
  return picture.palette.hues[note.hue] ?? picture.palette.ink;
}

/** A note that has not been released yet is drawn for at least a moment. */
function endOf({ start, end }: ScoreNote): number {
  return end ?? start + 1;
}

function isInView({ scale, width }: Picture, note: ScoreNote, ringing = 0): boolean {
  return note.start < scale.time(width) && (note.end ?? Infinity) + ringing > scale.time(0);
}

function pitchHeight(element: SoundElement, row: Row, pitch: number): number {
  const [low, high] = RANGES[element] ?? [0, 127];
  const height = clamp((pitch - low) / (high - low), 0, 1);
  return row.top + row.height * (0.9 - 0.8 * height);
}

/** From 0 to 1 over the first seconds of the sound, so that it does not begin with an edge. */
function beginning({ start }: Picture, time: number): number {
  return ease((time - start) / BEGINNING);
}

/** The colours of the chords along the time axis. */
function harmonyGradient(
  { score, scale, width, palette }: Picture,
  context: CanvasRenderingContext2D,
): CanvasGradient {
  const gradient = context.createLinearGradient(0, 0, width, 0);
  const place = (time: number) => clamp(scale.x(time) / width, 0, 1);
  let current: number | undefined;
  for (const { start, hue } of score.chords) {
    if (hue === current) continue;
    const colour = (index: number) => palette.hues[index] ?? palette.ink;
    gradient.addColorStop(place(start), colour(current ?? hue));
    gradient.addColorStop(place(start + COLOUR_CHANGE), colour(hue));
    current = hue;
  }
  return gradient;
}

/** A shape that swells from a point and returns to one, thickest at `peak` of its length. */
function swell(x0: number, x1: number, middle: number, height: number, peak: number): Path2D {
  const path = new Path2D();
  const top = lerp(x0, x1, peak);
  const [a, b] = [lerp(x0, top, 0.45), lerp(x0, top, 0.55)];
  const [c, d] = [lerp(top, x1, 0.4), lerp(top, x1, 0.5)];
  path.moveTo(x0, middle);
  path.bezierCurveTo(a, middle, b, middle - height, top, middle - height);
  path.bezierCurveTo(c, middle - height, d, middle, x1, middle);
  path.bezierCurveTo(d, middle, c, middle + height, top, middle + height);
  path.bezierCurveTo(b, middle + height, a, middle, x0, middle);
  return path;
}

/** A band around a line, from one moment to another, as far as it can be seen. */
function ribbon(
  { scale, width }: Picture,
  start: number,
  end: number,
  middle: (time: number) => number,
  thickness: (time: number) => number,
  step = 4,
): Path2D {
  const path = new Path2D();
  const from = Math.max(scale.x(start), 0);
  const to = end === Infinity ? width : Math.min(scale.x(end), width);
  const count = Math.max(Math.ceil((to - from) / step), 2);
  const points = Array.from({ length: count + 1 }, (_, index) => {
    const x = lerp(from, to, index / count);
    const time = scale.time(x);
    return { x, middle: middle(time), thickness: thickness(time) };
  });
  for (const point of points) path.lineTo(point.x, point.middle - point.thickness);
  for (const point of points.reverse()) path.lineTo(point.x, point.middle + point.thickness);
  path.closePath();
  return path;
}

export function lerp(from: number, to: number, part: number): number {
  return from + (to - from) * part;
}

/** From 0 to 1 with a soft start and end. */
export function ease(part: number): number {
  const inside = clamp(part, 0, 1);
  return inside * inside * (3 - 2 * inside);
}
