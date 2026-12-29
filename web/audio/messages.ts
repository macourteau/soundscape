import type { Command, SampleTime, SaveFormat, SaveManner, Update } from './wasm/soundscape_wasm';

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
  Moment,
  Offer,
  Reach,
  SampleTime,
  SaveFormat,
  SaveManner,
  SceneMark,
  SceneState,
  SeekChoice,
  SeekProgress,
  Temperature,
  TimedEvent,
  Timeline,
  Update,
} from './wasm/soundscape_wasm';

/** A part of the timeline to save. */
export interface StretchRequest {
  from: SampleTime;
  to: SampleTime;
  format: SaveFormat;
  manner: SaveManner;
}

/** A file in the browser's private storage. Reading it needs no memory for the whole. */
export interface FinishedFile {
  /** What the engine calls it, such as `mix.wav`. */
  name: string;
  file: File;
}

/** What the page can ask for. */
export type PageRequest =
  | { type: 'command'; command: Command }
  /** Answered with the file once it is written, or with none if that was cancelled. */
  | { type: 'save'; stretch: StretchRequest }
  | { type: 'cancelSaving' }
  /** Answered with a replay file of the whole timeline as shown. */
  | { type: 'replay' }
  /** Stopping is answered with the files of the recording. */
  | { type: 'record'; action: 'start' | 'stop' | 'discard' };

/** What the page sends to the session's Worker. */
export type PageMessage =
  /**
   * Continues the saved timeline, or starts one with this seed. Its audio goes to the player at the
   * other end of the port.
   */
  | { type: 'start'; seed: number; player: MessagePort }
  /** The answer is a `done` or `refused` with the same id. */
  | (PageRequest & { id: number });

/**
 * Where a timeline comes from. After an update of the engine, or if the saved one is damaged, a new
 * one keeps only the settings.
 */
export type Opening = 'new' | 'continued' | 'settingsKept';

/** What the session's Worker sends to the page. */
export type SessionMessage =
  /** Playback can begin, at once or as soon as the sound of a saved timeline is prepared. */
  | { type: 'started'; opening: Opening }
  /** The sound of a saved timeline is prepared, or of where playback went while it was paused. */
  | { type: 'prepared' }
  /** The timeline is not saved, or no longer. It is gone once the page is closed. */
  | { type: 'notSaving'; reason: string }
  | { type: 'done'; id: number; files: FinishedFile[] }
  /** The command was invalid and changed nothing. */
  | { type: 'refused'; id: number; reason: string }
  | { type: 'updates'; updates: Update[] }
  /** How much of a stretch is saved. */
  | { type: 'saving'; percent: number }
  /** The recording had to end, or its end is missing. The files hold what there is of it. */
  | { type: 'recordingBroken'; reason: string; files: FinishedFile[] }
  /**
   * The session stopped working. The report is a replay file that leads there. There is none if the
   * session never got as far as a timeline.
   */
  | { type: 'failed'; reason: string; report: FinishedFile | undefined };
