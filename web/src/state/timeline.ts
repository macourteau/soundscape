import type {
  ControlChange,
  LoggedChange,
  SampleTime,
  SoundEvent,
  TimedEvent,
  Timeline,
  Update,
} from '../../audio/messages';
import type { ExtraUpdate, Press } from '../session/sound';

/** A control that got another value. */
export interface TimedChange {
  time: SampleTime;
  change: ControlChange;
}

/** What the page knows of the timeline: the recorded part and what is planned after it. */
export interface KnownTimeline extends Omit<Timeline, 'changes' | 'scenes'> {
  changes: TimedChange[];
  /** What is going to happen after `end`. */
  planned: TimedEvent[];
  /** Buttons that were pressed and belong in the row of changes. */
  pressed: Press[];
}

export const NOTHING_YET: KnownTimeline = {
  end: 0,
  events: [],
  changes: [],
  levels: [],
  planned: [],
  pressed: [],
};

/** The timeline after an update. Updates about other things leave it as it is. */
export function followTimeline(
  timeline: KnownTimeline,
  update: Update | ExtraUpdate,
): KnownTimeline {
  if (update === 'seekFailed') return timeline;
  if ('timeline' in update) {
    const { end, events, changes, levels, scenes } = update.timeline;
    return {
      ...{ end, levels, planned: [] },
      events: events.filter(isShown),
      changes: changes.flatMap(controlChange),
      pressed: [...changes.flatMap(coursePress), ...scenes.flatMap(scenePress)],
    };
  }
  if ('cut' in update) return cut(timeline, update.cut);
  if ('event' in update) {
    if (!isShown(update.event)) return timeline;
    const { event } = update;
    return { ...recordedUntil(timeline, event.time), events: [...timeline.events, event] };
  }
  if ('change' in update) {
    const { change } = update;
    return {
      ...recordedUntil(timeline, change.time),
      changes: [...timeline.changes, ...controlChange(change)],
      pressed: [...timeline.pressed, ...coursePress(change)],
    };
  }
  if ('sceneMark' in update) {
    const { sceneMark } = update;
    const pressed = [...timeline.pressed, ...scenePress(sceneMark)];
    return { ...recordedUntil(timeline, sceneMark.time), pressed };
  }
  if ('levels' in update) {
    const { levels } = update;
    return { ...recordedUntil(timeline, levels.time), levels: [...timeline.levels, levels] };
  }
  if ('planned' in update) {
    const { from, events } = update.planned;
    const planned = [...before(timeline.planned, from), ...events.filter(isShown)];
    return { ...timeline, planned };
  }
  if ('pressed' in update) return { ...timeline, pressed: [...timeline.pressed, update.pressed] };
  if ('reach' in update) return forgetBefore(timeline, update.reach.earliest);
  return timeline;
}

/** Everything that happened or is planned, in order. */
export function allEvents({ events, planned }: KnownTimeline): TimedEvent[] {
  return [...events, ...planned];
}

/** A gliding tempo is a long series of events, and nothing on the page shows them. */
function isShown({ event }: TimedEvent): boolean {
  return !('tempo' in event);
}

function controlChange({ time, change }: LoggedChange): TimedChange[] {
  if ('course' in change) return [];
  return [{ time, change: 'set' in change ? change.set : change.glide }];
}

/** "Stay like this" and "Move on" are changes that set no control. */
function coursePress({ time, change }: LoggedChange): Press[] {
  if (!('course' in change) || change.course === 'free') return [];
  return [{ time, what: 'stay' in change.course ? 'stay' : 'moveOn' }];
}

/**
 * The scene at the very start is what the timeline began with, not a choice made on it. Gliding back
 * to controls that no scene is known for has no name to show.
 */
function scenePress({ time, name }: Timeline['scenes'][number]): Press[] {
  return time === 0 || name === null ? [] : [{ time, what: { scene: name } }];
}

/** What was planned up to this moment has now happened, or never will. */
function recordedUntil(timeline: KnownTimeline, time: number): KnownTimeline {
  const planned = timeline.planned.filter((timed) => timed.time > time);
  return {
    ...timeline,
    end: Math.max(timeline.end, time),
    planned: planned.length < timeline.planned.length ? planned : timeline.planned,
  };
}

function cut(timeline: KnownTimeline, time: number): KnownTimeline {
  return {
    end: time,
    events: before(timeline.events, time),
    changes: before(timeline.changes, time),
    levels: before(timeline.levels, time),
    planned: [],
    pressed: before(timeline.pressed, time),
  };
}

function before<T extends { time: number }>(timed: T[], end: number): T[] {
  return timed.filter(({ time }) => time < end);
}

/** Forgets what can no longer be reached, except events that are still in force. */
function forgetBefore(timeline: KnownTimeline, start: number): KnownTimeline {
  const first = timeline.events.findIndex(({ time }) => time >= start);
  const old = first < 0 ? timeline.events : timeline.events.slice(0, first);
  const recent = first < 0 ? [] : timeline.events.slice(first);
  const inForce = new Map<string, TimedEvent>();
  for (const timed of old) {
    const subject = subjectOf(timed.event);
    inForce.delete(subject);
    if (!('noteOff' in timed.event)) inForce.set(subject, timed);
  }
  const since = <T extends { time: number }>(timed: T[]) =>
    timed.filter(({ time }) => time >= start);
  return {
    ...timeline,
    events: [...inForce.values(), ...recent],
    changes: since(timeline.changes),
    levels: since(timeline.levels),
    pressed: since(timeline.pressed),
  };
}

/** What an event is about. It is in force until the next one about the same. */
function subjectOf(event: SoundEvent): string {
  if ('noteOn' in event) return `note ${event.noteOn.id}`;
  if ('noteOff' in event) return `note ${event.noteOff.id}`;
  if ('instrument' in event) return `instrument ${event.instrument.element}`;
  return Object.keys(event)[0] ?? '';
}
