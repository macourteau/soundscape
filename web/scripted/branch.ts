import type { Levels, TimedEvent } from '../audio/messages';
import { type Press, SAMPLE_RATE } from '../src/session/sound';
import { type Controls, withChange } from '../src/state/controls';
import type { TimedChange } from '../src/state/timeline';
import { guessMusic } from '../src/timeline/guess';
import type { History } from './states';

/** How far ahead the notes are known, in samples. */
const PLAN = 15 * SAMPLE_RATE;

/** One line of played time, with the music that is planned after it. */
export class Branch {
  end = 0;
  events: TimedEvent[] = [];
  changes: TimedChange[] = [];
  levels: Levels[] = [];
  pressed: Press[] = [];
  /** Changes from the present on that are waiting to be replayed. */
  waiting: TimedChange[] = [];
  /** Events after the end. */
  coming: TimedEvent[] = [];
  #composedUntil = 0;

  /** A branch on which all of this has happened. */
  static withHistory(start: Controls, { length, changes, pressed }: History): Branch {
    const branch = new Branch();
    let controls = start;
    for (const { at, change } of changes) {
      branch.play(controls, at * SAMPLE_RATE);
      branch.changes.push({ time: at * SAMPLE_RATE, change });
      controls = withChange(controls, change);
      branch.replan();
    }
    branch.play(controls, length * SAMPLE_RATE);
    branch.pressed = pressed.map(({ at, what }) => ({ time: at * SAMPLE_RATE, what }));
    return branch;
  }

  /** Plays up to a moment. Returns what happened. */
  play(controls: Controls, until: number): { events: TimedEvent[]; levels: Levels[] } {
    this.compose(controls, until);
    const events = this.coming.filter(({ time }) => time < until);
    const { levels } = guessMusic(controls, this.end / SAMPLE_RATE, until / SAMPLE_RATE);
    this.coming = this.coming.filter(({ time }) => time >= until);
    this.events.push(...events);
    this.levels.push(...levels);
    this.end = until;
    return { events, levels };
  }

  /** Plans as far ahead as usual. Returns whether anything was added. */
  compose(controls: Controls, now = this.end): boolean {
    const until = now + PLAN;
    // A second at a time is enough.
    if (until < this.#composedUntil + SAMPLE_RATE) return false;
    const from = this.#composedUntil / SAMPLE_RATE;
    const { events } = guessMusic(controls, from, until / SAMPLE_RATE);
    this.coming = [...this.coming, ...events].sort((a, b) => a.time - b.time);
    this.#composedUntil = until;
    return true;
  }

  /** Drops what is planned, except the ends of notes that have started. */
  replan(): void {
    const started = new Set(
      this.events.flatMap(({ event }) => ('noteOn' in event ? [event.noteOn.id] : [])),
    );
    this.coming = this.coming.filter(({ event }) => {
      return 'noteOff' in event && started.has(event.noteOff.id);
    });
    this.#composedUntil = this.end;
  }

  /** The same past up to a moment, with another future. */
  cutAt(time: number): Branch {
    const before = <T extends { time: number }>(timed: T[]) =>
      timed.filter((entry) => entry.time < time);
    const branch = new Branch();
    branch.end = time;
    branch.events = before(this.events);
    branch.changes = before(this.changes);
    branch.levels = before(this.levels);
    branch.pressed = before(this.pressed);
    branch.waiting = this.waiting;
    branch.coming = [...this.events, ...this.coming].filter((timed) => timed.time >= time);
    branch.replan();
    return branch;
  }
}
