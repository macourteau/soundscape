import type {
  Amount,
  Command,
  ControlChange,
  Opening,
  SampleTime,
  StretchRequest,
  Update,
} from '../../audio/messages';

export const SAMPLE_RATE = 48_000;

/** Playback and its session, as the page sees them. */
export interface Sound {
  /** Call it directly in a click or key handler; browsers refuse sound otherwise. */
  play(): Promise<void>;
  pause(): Promise<void>;
  /** Sets the master volume, from 0 to 1. */
  setVolume(volume: number): void;
  /** Rejects with the reason if the command is refused. */
  send(command: Command): Promise<void>;
  /** The moment of the timeline that is heard. */
  readonly position: SampleTime;
  /** Where playback is going: to the end of a seek under way, or nowhere else than it is. */
  readonly destination: SampleTime;
  /** Frames of audio that were heard, wherever on the timeline. */
  readonly playedFrames: number;
  readonly files: Files;
  /** Missing while the session cannot do any of it. The page then disables those controls. */
  readonly extras?: Extras;
}

/** What the page wants to hear about. */
export interface SoundListener {
  /** Things that happened, about 200 ms before they are heard. */
  onUpdates(updates: (Update | ExtraUpdate)[]): void;
  /** The session is ready to play. */
  onStart(opening: Opening): void;
  /** The timeline is not saved, or no longer, for this reason. */
  onNotSaving(reason: string): void;
  /** The session stopped working. */
  onFailure(reason: string): void;
}

export type StartSound = (listener: SoundListener) => Sound;

/** Recording, and saving what was heard already. Each request may be refused. */
export interface Files {
  /**
   * Starts to record what is heard, and discards the last recording. If the recording has to end by
   * itself, `onBroken` hears why. What there is of it is kept as if it had been stopped.
   */
  startRecording(onBroken: (reason: string) => void): Promise<void>;
  /** Ends the recording and keeps it until it is discarded. */
  stopRecording(): Promise<void>;
  downloadRecording(): Promise<void>;
  discardRecording(): Promise<void>;
  /**
   * Saves one stretch at a time. Resolves with the name of the file once it is written, or with
   * nothing if that was cancelled. `onProgress` hears how much is done, in percent.
   */
  saveStretch(
    stretch: StretchRequest,
    onProgress: (percent: number) => void,
  ): Promise<string | undefined>;
  cancelSaving(): Promise<void>;
}

/** What the listener can ask for that the session has no command for. Each may be refused. */
export interface Extras {
  /** Glides to the values of a scene. */
  changeScene(scene: SceneChoice): Promise<void>;
  /** Glides back from the scene change that is going on. */
  cancelSceneChange(): Promise<void>;
  stayLikeThis(): Promise<void>;
  moveOn(): Promise<void>;
}

/** A scene of the engine by its name, or one of the listener's own with all its values. */
export interface SceneChoice {
  name: string;
  controls?: ControlChange[];
}

/** What the page has to show that the session has no update for. */
export type ExtraUpdate =
  | { temperature: Temperature }
  /** The scene chosen last. */
  | { scene: string }
  /** A button that belongs in the row of changes on the timeline. */
  | { pressed: Press };

export interface Temperature {
  /** The current value. */
  now: Amount;
  /** Until when "Stay like this" holds. */
  holdsUntil?: SampleTime;
}

export interface Press {
  time: SampleTime;
  what: 'stay' | 'moveOn' | { scene: string };
}
