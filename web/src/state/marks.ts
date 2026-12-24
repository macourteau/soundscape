import type { ControlChange } from '../../audio/messages';
import { type Press, SAMPLE_RATE } from '../session/sound';
import { controlName } from './controls';
import type { TimedChange } from './timeline';

/** What the listener did at one moment, for the row of changes. */
export interface ChangeMark {
  /** In seconds. */
  start: number;
  changes: ControlChange[];
  pressed?: Press;
}

/** Changes of the same control within this time are one movement of a slider. */
const MOVEMENT = 4;

/** Changes that come this close together have one cause, such as a choice after a seek. */
const TOGETHER = 0.5;

/** Groups changes into marks. Buttons have marks of their own, with the changes they caused. */
export function changeMarks(changes: TimedChange[], pressed: Press[]): ChangeMark[] {
  const marks: (ChangeMark & { end: number })[] = pressed.map((press) => {
    const start = press.time / SAMPLE_RATE;
    return { start, end: start, changes: [], pressed: press };
  });
  for (const { time, change } of changes) {
    const start = time / SAMPLE_RATE;
    const name = controlName(change);
    const mark = marks.findLast((mark) => {
      const hasControl = mark.changes.some((earlier) => controlName(earlier) === name);
      return (
        Math.abs(start - mark.start) < TOGETHER || (hasControl && start - mark.end < MOVEMENT)
      );
    });
    if (mark) {
      mark.changes = [...mark.changes.filter((earlier) => controlName(earlier) !== name), change];
      mark.end = start;
    } else {
      marks.push({ start, end: start, changes: [change] });
    }
  }
  return marks.sort((a, b) => a.start - b.start);
}
