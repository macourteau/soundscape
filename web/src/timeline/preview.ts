import type { SeekChoice, SoundElement } from '../../audio/messages';
import { keepsNotes } from '../state/controls';
import type { LevelCurve } from '../state/levels';
import type { ChangeMark } from '../state/marks';
import type { Score } from '../state/score';
import { fillShapes } from './fill';
import { ROWS, type Rows } from './layout';
import type { Palette } from './palette';
import { type Shape, shapesOf } from './shapes';

/** A small picture of a part of the timeline. */
export interface Preview {
  score: Score;
  levels: LevelCurve;
  /** In seconds. */
  from: number;
  to: number;
  /**
   * How it is drawn: in colour as it was or will be, pale if it is only a guess, or as outlines if
   * it stands for notes without their sound.
   */
  manner: 'exact' | 'guess' | 'notes';
}

/** Shares of the height, from the top. */
const SHARES: Record<SoundElement, number> = {
  leads: 0.8,
  bells: 1,
  pads: 1.5,
  tunedNoise: 0.7,
  drone: 0.9,
  bass: 0.8,
  percussion: 0.4,
  noise: 1.1,
};

const MARGIN = 5;

/**
 * What a stretch sounds like if a seek goes to its start with one of the choices.
 *
 * The page only knows the notes that were played. They stay the same if just levels, brightness,
 * reverb or echo differ; otherwise the picture is a guess.
 */
export function previewOfChoice(
  choice: SeekChoice,
  known: { score: Score; levels: LevelCurve; marks: ChangeMark[] },
  from: number,
  to: number,
): Preview {
  const { score, levels } = known;
  if (choice === 'replayChanges') return { score, levels, from, to, manner: 'exact' };
  const marks = known.marks.filter(({ start }) => start >= from && start <= to);
  const changes = marks.flatMap(({ changes }) => changes);
  const changed = new Set(
    changes.flatMap((change) => ('level' in change ? [change.level.element] : [])),
  );
  const isExact = changes.every(keepsNotes) && !marks.some(({ pressed }) => pressed);
  const settled = choice === 'keepCurrent' ? to : from;
  return {
    ...{ score, from, to },
    levels: (element, seconds) => levels(element, changed.has(element) ? settled : seconds),
    manner: isExact ? 'exact' : 'guess',
  };
}

export function paintPreview(canvas: HTMLCanvasElement, preview: Preview, palette: Palette): void {
  const context = canvas.getContext('2d');
  if (!context) return;
  const [width, height] = [canvas.clientWidth, canvas.clientHeight];
  // Small pages have no room for some of the pictures.
  if (width === 0) return;
  const density = Math.min(devicePixelRatio, 2);
  canvas.width = Math.round(width * density);
  canvas.height = Math.round(height * density);
  context.scale(density, density);

  const { score, levels, from, to, manner } = preview;
  const scale = {
    x: (time: number) => ((time - from) / (to - from)) * width,
    time: (x: number) => from + (x / width) * (to - from),
  };
  const picture = { score, levels, scale, width, palette, rows: rowsIn(height), start: -Infinity };
  const shapes = shapesOf(picture, context);
  if (manner === 'notes') {
    outline(context, shapes, palette);
  } else {
    const single = manner === 'guess' ? `${palette.soft}59` : undefined;
    fillShapes(context, shapes, { width, height }, palette, single);
  }
}

/** MIDI holds notes. Noise has none that would mean anything elsewhere. */
function outline(context: CanvasRenderingContext2D, shapes: Shape[], palette: Palette): void {
  context.strokeStyle = palette.ink;
  context.lineWidth = 1.1;
  for (const { path, style } of shapes) {
    if (style === 'solid' || style === 'layered') context.stroke(path);
  }
}

function rowsIn(height: number): Rows {
  const total = Object.values(SHARES).reduce((sum, share) => sum + share, 0);
  let top = MARGIN;
  const rows = ROWS.map(({ element }) => {
    const rowHeight = ((height - 2 * MARGIN) * SHARES[element]) / total;
    const row = { top, height: rowHeight, middle: top + rowHeight / 2 };
    top += rowHeight;
    return [element, row] as const;
  });
  return Object.fromEntries(rows) as Rows;
}
