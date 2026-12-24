import { vi } from 'vitest';
import { Playhead } from '../../audio/playhead';
import type {
  Command,
  ControlChange,
  HarmonicPlan,
  LoggedChange,
  TimedEvent,
} from '../../audio/messages';
import {
  type Files,
  SAMPLE_RATE,
  type Sound,
  type SoundListener,
  type StartSound,
} from '../session/sound';
import { allChanges, type Controls } from '../state/controls';

/** Frames that the session is ahead of the listener. */
export const LEAD = 10 * 1024;

/** Controls that some tests change one of. */
export const CONTROLS: Controls = {
  level: {
    noise: { low: 250, high: 350 },
    tunedNoise: { low: 200, high: 450 },
    drone: { low: 600, high: 600 },
    pads: { low: 550, high: 800 },
    bass: { low: 600, high: 600 },
    bells: { low: 450, high: 700 },
    leads: { low: 350, high: 600 },
    percussion: { low: 0, high: 0 },
  },
  instruments: {
    noise: ['brown'],
    tunedNoise: ['airy', 'glassy'],
    drone: ['slowOrgan', 'softReed'],
    pads: ['warmAnalogue', 'bowedMetal'],
    bass: ['round', 'rubber', 'sub'],
    bells: ['smallGlass', 'bronze'],
    leads: ['softPluck', 'glidingSine'],
    percussion: [],
  },
  brightness: 460,
  tempo: 60_000,
  eventfulness: 460,
  temperature: 420,
  pulse: 300,
  bassStyle: 'long',
  key: 2,
  mode: 'dorian',
  keyMayChange: false,
  modeMayChange: true,
  reverb: 600,
  echo: 350,
};

/** Files that are done at once. */
function fakeFiles() {
  const done = () => Promise.resolve();
  return {
    startRecording: vi.fn<Files['startRecording']>(done),
    stopRecording: vi.fn(done),
    downloadRecording: vi.fn(done),
    discardRecording: vi.fn(done),
    saveStretch: vi.fn<Files['saveStretch']>(() => Promise.resolve('a.wav')),
    cancelSaving: vi.fn(done),
    saveReplay: vi.fn<Files['saveReplay']>(() => Promise.resolve('a.json')),
  };
}

/** A sound that only does what a test tells it to. */
export class FakeSound implements Sound {
  readonly #head = new Playhead();
  readonly files = fakeFiles();
  readonly sent: Command[] = [];
  readonly play = vi.fn(() => Promise.resolve());
  readonly pause = vi.fn(() => Promise.resolve());
  readonly setVolume = vi.fn();
  readonly forget = vi.fn<Sound['forget']>(() => Promise.resolve());
  listener: SoundListener | undefined;
  /** Why the next command is refused. */
  refusal: string | undefined;

  readonly start: StartSound = (listener) => {
    this.listener = listener;
    return this;
  };

  get position(): number {
    return this.#head.position;
  }

  get destination(): number {
    return this.#head.destination;
  }

  get playedFrames(): number {
    return this.#head.playedFrames;
  }

  set playedFrames(frames: number) {
    this.#head.advanceTo(frames);
  }

  send(command: Command): Promise<void> {
    this.sent.push(command);
    const { refusal } = this;
    this.refusal = undefined;
    return refusal === undefined ? Promise.resolve() : Promise.reject(new Error(refusal));
  }

  tell(...updates: Parameters<SoundListener['onUpdates']>[0]): void {
    for (const update of updates) {
      if (typeof update === 'object' && ('moved' in update || 'seek' in update)) {
        this.#head.follow(update);
      }
    }
    this.listener?.onUpdates(updates);
  }

  /** The first messages of a session, at a moment in seconds. All of it has been heard. */
  begin(seconds = 0, controls = CONTROLS): void {
    this.tell(
      { timeline: { end: seconds * SAMPLE_RATE, events: [], changes: [], levels: [], scenes: [] } },
      { controls: allChanges(controls) },
      { moved: { frame: 0, time: seconds * SAMPLE_RATE, dropped: false } },
    );
  }
}

/** Gives a test the parts of the browser that the page's state uses. Returns what is stored. */
export function stubBrowser(): Map<string, string> {
  const stored = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (name: string) => stored.get(name) ?? null,
    setItem: (name: string, value: string) => stored.set(name, value),
  });
  vi.stubGlobal('document', { hidden: false, addEventListener: vi.fn() });
  return stored;
}

/** A moment in samples. */
export function at(seconds: number): number {
  return seconds * SAMPLE_RATE;
}

export function noteOn(
  seconds: number,
  id: number,
  { element = 'bells', pitch = 74 }: { element?: 'bells' | 'leads' | 'pads'; pitch?: number } = {},
): TimedEvent {
  return { time: at(seconds), event: { noteOn: { id, element, pitch, velocity: 80 } } };
}

export function noteOff(seconds: number, id: number): TimedEvent {
  return { time: at(seconds), event: { noteOff: { element: 'bells', id } } };
}

export function harmony(seconds: number, plan: Partial<HarmonicPlan> = {}): TimedEvent {
  const chord = { root: 2, tones: [2, 5, 9, 0] };
  const usual = { key: 2, mode: 'dorian', chord, next: chord } as const;
  const ends = { chordEnds: at(seconds + 40), nextEnds: at(seconds + 80) };
  return { time: at(seconds), event: { harmony: { ...usual, ...ends, ...plan } } };
}

export function change(seconds: number, change: ControlChange) {
  return { time: at(seconds), change };
}

/** The same as the session tells it. */
export function logged(seconds: number, set: ControlChange): LoggedChange {
  return { time: at(seconds), change: { set } };
}
