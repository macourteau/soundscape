/**
 * What the page and the session tell each other.
 *
 * The same shapes as in `crates/session/src/message.rs`, from which they will be generated.
 */

/** A moment, counted in samples from the start of the timeline. */
export type SampleTime = number;

/** A setting from 0 to 1, in whole thousandths. */
export type Amount = number;

/** Thousandths of a beat per minute, from 30 000 to 120 000. */
export type Tempo = number;

/** 0 is C, 11 is B. */
export type PitchClass = number;

export type SoundElement =
  'noise' | 'tunedNoise' | 'drone' | 'pads' | 'bass' | 'bells' | 'leads' | 'percussion';

export type InstrumentId =
  | 'brown'
  | 'airy'
  | 'glassy'
  | 'slowOrgan'
  | 'softReed'
  | 'warmAnalogue'
  | 'bowedMetal'
  | 'round'
  | 'rubber'
  | 'sub'
  | 'smallGlass'
  | 'bronze'
  | 'softPluck'
  | 'glidingSine';

export type Mode = 'lydian' | 'major' | 'mixolydian' | 'dorian' | 'minor' | 'phrygian';

export type BassStyle = 'long' | 'plucked';

/** A range the level wanders within, or a fixed value when both ends are equal. */
export interface LevelRange {
  low: Amount;
  high: Amount;
}

export type ControlChange =
  | { level: { element: SoundElement; range: LevelRange } }
  | { instruments: { element: SoundElement; allowed: InstrumentId[] } }
  | { brightness: Amount }
  | { tempo: Tempo }
  | { eventfulness: Amount }
  | { temperature: Amount }
  | { pulse: Amount }
  | { bassStyle: BassStyle }
  | { key: PitchClass }
  | { mode: Mode }
  | { keyMayChange: boolean }
  | { modeMayChange: boolean }
  | { reverb: Amount }
  | { echo: Amount };

export interface Chord {
  root: PitchClass;
  tones: PitchClass[];
}

export interface HarmonicPlan {
  key: PitchClass;
  mode: Mode;
  chord: Chord;
  chordEnds: SampleTime;
  next: Chord;
  nextEnds: SampleTime;
}

export interface Note {
  id: number;
  element: SoundElement;
  /** 69 is the A of 440 Hz, and each step is a semitone. */
  pitch: number;
  /** From 1 to 127. */
  velocity: number;
}

export type SoundEvent =
  | { tempo: Tempo }
  | { harmony: HarmonicPlan }
  | { instrument: { element: SoundElement; instrument: InstrumentId } }
  | { noteOn: Note }
  | { noteOff: { element: SoundElement; id: number } };

export interface TimedEvent {
  time: SampleTime;
  event: SoundEvent;
}

export interface LoggedChange {
  time: SampleTime;
  change: ControlChange;
}

export interface Levels {
  time: SampleTime;
  /** In thousandths, in the order of the engine's elements. */
  levels: number[];
}

export interface Timeline {
  end: SampleTime;
  events: TimedEvent[];
  changes: LoggedChange[];
  levels: Levels[];
}

export type SeekChoice = 'replayChanges' | 'keepCurrent' | 'restoreEarlier';

export type Command =
  | { setControl: ControlChange }
  | { setPaused: boolean }
  | { seek: { to: SampleTime; hidden: boolean } }
  | { choose: SeekChoice }
  | 'cancelSeek'
  | 'return';

export interface SeekProgress {
  target: SampleTime;
  asking: boolean;
  /** How much of the preparation is done. */
  percent: number;
}

export interface Offer {
  /** Where the last seek started. */
  origin: SampleTime;
  /** Whether changes are replayed without a question, so that a choice can still be made. */
  choices: boolean;
}

export interface Reach {
  earliest: SampleTime;
  saved: boolean;
}

export type Update =
  | { timeline: Timeline }
  | { cut: SampleTime }
  | { event: TimedEvent }
  | { change: LoggedChange }
  | { levels: Levels }
  | { planned: { from: SampleTime; events: TimedEvent[] } }
  | { controls: ControlChange[] }
  | { moved: { frame: number; time: SampleTime; dropped: boolean } }
  | { seek: SeekProgress | undefined }
  | { offer: Offer | undefined }
  | { reach: Reach }
  | 'seekFailed';
