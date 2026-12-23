import type { Command, Update } from './wasm/soundscape_wasm';

// `Element` and `Event` are also names of browser types.
export type {
  Amount,
  BassStyle,
  Chord,
  Command,
  ControlChange,
  Element as SoundElement,
  Event as SoundEvent,
  HarmonicPlan,
  InstrumentId,
  LevelRange,
  Levels,
  LoggedChange,
  Mode,
  Offer,
  Reach,
  SampleTime,
  SeekChoice,
  SeekProgress,
  TimedEvent,
  Timeline,
  Update,
} from './wasm/soundscape_wasm';

/** What the page sends to the session's Worker. */
export type PageMessage =
  /**
   * Continues the saved timeline, or starts one with this seed. Its audio goes to the player at the
   * other end of the port.
   */
  | { type: 'start'; seed: number; player: MessagePort }
  /** Asks for something. The answer is a `done` or `refused` with the same id. */
  | { type: 'command'; id: number; command: Command };

/** What the session's Worker sends to the player: a chunk to play after the others, or chunks to
 * play instead of all that it has not played yet. */
export type PlayerMessage = Float32Array<ArrayBuffer> | Float32Array<ArrayBuffer>[];

/**
 * Where a timeline comes from. After an update of the engine, or if the saved one is damaged, a new
 * one keeps only the settings.
 */
export type Opening = 'new' | 'continued' | 'settingsKept';

/** What the session's Worker sends to the page. */
export type SessionMessage =
  /** The first audio is ready to be played. */
  | { type: 'started'; opening: Opening }
  /** The timeline is not saved, or no longer. Seeking then reaches back 5 minutes. */
  | { type: 'notSaving'; reason: string }
  | { type: 'done'; id: number }
  /** The command was invalid and changed nothing. */
  | { type: 'refused'; id: number; reason: string }
  | { type: 'updates'; updates: Update[] }
  /** The session stopped working. */
  | { type: 'failed'; reason: string };
