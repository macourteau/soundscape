import type { SoundElement } from '../../audio/messages';
import type { Part } from '../state/keeping';
import type { ChangeMark } from '../state/marks';
import type { ChordChange } from '../state/score';
import { duration } from '../words';
import { fillShapes } from './fill';
import { clamp, type Layout } from './layout';
import type { Palette } from './palette';
import { LONGEST, type TimeScale } from './scale';
import type { Shape } from './shapes';

/** One moment of the timeline, ready to be painted. */
export interface Frame {
  context: CanvasRenderingContext2D;
  layout: Layout;
  scale: TimeScale;
  palette: Palette;
  /** Width of the part that shows the next seconds. */
  ahead: number;
  /** Where the part that was heard starts and ends, in pixels. */
  start: number;
  now: number;
  /** Where playback was before a seek, as long as it has not caught up. */
  origin: number | undefined;
}

const FONT = 'Optima, Candara, "URW Classico", "Gill Sans", sans-serif';

/** Elements that play separate notes, and so have something to announce. */
const ANNOUNCED = new Set<SoundElement>(['leads', 'bells', 'bass', 'percussion']);

/** Heights of the foot, from the bottom. */
const TIMES = 13;
const CHANGES = 37;
const CLEAR_FOOT = 26;

/** Ages that are written below the timeline, in seconds. */
const AGES = [30, 60, 120, 300, 600, 1200, 1800, 2700, 3600];

/** What was heard is solid. What comes next is an outline that fades out. */
export function paintSounds(frame: Frame, shapes: Shape[]): void {
  const { context, layout, palette, now, scale, ahead } = frame;
  const size = { width: scale.width, height: layout.height };
  const end = scale.width + ahead;
  within(frame, 0, now, () => {
    fillShapes(context, shapes, size, palette);
  });
  within(frame, now, end, () => {
    context.lineWidth = 1.25;
    for (const { element, path, fill } of shapes) {
      if (!ANNOUNCED.has(element)) continue;
      context.fillStyle = palette.ground;
      context.globalAlpha = 0.8;
      context.fill(path);
      context.globalAlpha = 1;
      context.strokeStyle = fill;
      context.stroke(path);
    }
    const fading = context.createLinearGradient(scale.width, 0, end, 0);
    fading.addColorStop(0.35, '#0000');
    fading.addColorStop(1, '#000');
    context.globalCompositeOperation = 'destination-out';
    context.fillStyle = fading;
    context.fillRect(scale.width, 0, ahead, layout.height - CLEAR_FOOT);
    context.globalCompositeOperation = 'source-over';
  });
}

function within(frame: Frame, from: number, to: number, paint: () => void): void {
  if (to <= from) return;
  const { context, layout } = frame;
  context.save();
  context.beginPath();
  context.rect(from, 0, to - from, layout.height);
  context.clip();
  paint();
  context.restore();
}

/** The names of the chords, where there is room for them. */
export function paintChords(frame: Frame, chords: ChordChange[]): void {
  const { context, scale } = frame;
  write(frame);
  let free = 0;
  let last = '';
  chords.forEach(({ start, name }, index) => {
    const place = scale.x(start);
    const x = Math.max(place, 3);
    const next = chords[index + 1];
    const end = Math.min(next ? scale.x(next.start) : Infinity, scale.width);
    const width = context.measureText(name).width;
    if (name === last || place > scale.width || x < free || x + width > end - 2) return;
    context.fillText(name, x + (place > 3 ? 2 : 3), TIMES);
    free = x + width + 10;
    last = name;
  });
}

/** The line of times, and the words beside it. `selecting` and `returning` go from 0 to 1. */
export function paintTimes(
  frame: Frame,
  { hasBegun, selecting, returning }: { hasBegun: boolean; selecting: number; returning: number },
): void {
  const { context, layout, scale, palette, now } = frame;
  const y = layout.height - TIMES;
  const isNarrow = layout.room === 'narrow';
  const shown = 1 - selecting;

  write(frame, { isBold: true });
  const nowWidth = context.measureText('now').width / 2;
  const nowPlace = Math.max(now, nowWidth + 4);
  context.textAlign = 'center';
  context.globalAlpha = shown;
  context.fillText('now', nowPlace, y);

  write(frame);
  context.textAlign = 'center';
  let free = scale.width - (frame.origin === undefined ? nowWidth : 0);
  for (const age of hasBegun ? AGES : []) {
    if (age > Math.min(scale.present, LONGEST) + 1) break;
    const text = duration(age) + (age === 300 && scale.width > 700 ? ' ago' : '');
    const width = context.measureText(text).width / 2;
    const x = Math.max(scale.x(scale.present - age), width + 4);
    const isClear = Math.abs(x - nowPlace) > width + nowWidth + 8;
    if (x + width >= free - 14 || !isClear) continue;
    context.fillText(text, x, y);
    free = x - width;
  }

  write(frame, { colour: palette.soft });
  if (!isNarrow) {
    context.globalAlpha = shown * (1 - returning);
    context.fillText('next 15 s', scale.width + nowWidth + 10, y);
  }
  if (!isNarrow || scale.width > 200) {
    context.globalAlpha = returning;
    context.fillText('where you were', scale.width + 8, y);
  }
  context.globalAlpha = 1;
  context.fillText('Changes', scale.width + (isNarrow ? 8 : 10), layout.height - CHANGES);
}

function write(frame: Frame, { isBold = false, colour = frame.palette.ink } = {}): void {
  const { context, layout } = frame;
  context.font = `${isBold ? '700 ' : ''}${layout.room === 'narrow' ? 13 : 14}px ${FONT}`;
  context.fillStyle = colour;
  context.textAlign = 'left';
  context.textBaseline = 'middle';
}

/** An oval for each thing the listener changed. An outline is still to come. */
export function paintMarks(frame: Frame, marks: ChangeMark[]): void {
  const { context, layout, scale, palette, now } = frame;
  context.fillStyle = context.strokeStyle = palette.ink;
  context.lineWidth = 1.25;
  for (const { start } of marks) {
    const x = scale.x(start);
    if (x < 0 || x > scale.width + 2) continue;
    context.beginPath();
    context.ellipse(x, layout.height - CHANGES, 3, 8, 0, 0, 2 * Math.PI);
    if (x <= now + 3) context.fill();
    else context.stroke();
  }
}

/** A bar below everything that was recorded. */
export function paintRecorded(frame: Frame, parts: readonly Part[]): void {
  const { context, layout, scale, palette } = frame;
  context.fillStyle = palette.recorded;
  for (const { from, to } of parts) {
    const x = Math.max(0, scale.x(from));
    context.fillRect(x, layout.height - 4, Math.max(scale.x(to) - x, 2), 4);
  }
}

/** Everything outside the selected part steps back. `opacity` is from 0 to 1. */
export function paintSelection(frame: Frame, { from, to }: Part, opacity: number): void {
  const { context, layout, scale, palette } = frame;
  const [a, b] = [scale.x(from), scale.x(to)].map((x) => clamp(x, 0, scale.width)) as [
    number,
    number,
  ];
  context.fillStyle = palette.ground;
  context.globalAlpha = opacity * 0.62;
  context.fillRect(0, 0, a, layout.height - CLEAR_FOOT);
  context.fillRect(b, 0, scale.width - b, layout.height - CLEAR_FOOT);
  context.globalAlpha = 1;
  paintPost(frame, from, opacity);
  paintPost(frame, to, opacity);
}

/** A line at one moment, with an optional label on top. */
export function paintPost(frame: Frame, time: number, opacity: number, label?: string): void {
  if (opacity <= 0) return;
  const { context, layout, scale, palette } = frame;
  const x = scale.x(time);
  context.globalAlpha = Math.min(opacity, 1);
  context.fillStyle = palette.ink;
  context.fillRect(x - 1, 0, 2, layout.height);
  if (label !== undefined) {
    context.font = `700 14px ${FONT}`;
    const width = context.measureText(label).width + 18;
    const left = clamp(x - width / 2, 0, Math.max(0, scale.width - width + 40));
    context.beginPath();
    context.roundRect(left, 1, width, 23, 10);
    context.fill();
    context.fillStyle = palette.ground;
    context.textAlign = 'left';
    context.textBaseline = 'middle';
    context.fillText(label, left + 9, TIMES);
  }
  context.globalAlpha = 1;
}
