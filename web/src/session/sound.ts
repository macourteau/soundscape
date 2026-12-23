import type { Amount, Command, ControlChange, Opening, SampleTime, Update } from '../../audio/messages';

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

/** What the listener can ask for that the session has no command for. Each may be refused. */
export interface Extras {
  /** Glides to the values of a scene. */
  changeScene(scene: SceneChoice): Promise<void>;
  /** Glides back from the scene change that is going on. */
  cancelSceneChange(): Promise<void>;
  stayLikeThis(): Promise<void>;
  moveOn(): Promise<void>;
  startRecording(): Promise<void>;
  /** Ends the recording and keeps it until it is downloaded or discarded. */
  stopRecording(): Promise<void>;
  downloadRecording(): Promise<void>;
  discardRecording(): Promise<void>;
  /** Resolves with the name of the file once it is saved. */
  saveStretch(stretch: Stretch, format: SaveFormat, manner: SaveManner): Promise<string>;
}

/** A scene of the engine by its name, or one of the listener's own with all its values. */
export interface SceneChoice {
  name: string;
  controls?: ControlChange[];
}

export interface Stretch {
  from: SampleTime;
  to: SampleTime;
}

export type SaveFormat = 'audio' | 'midi';

export type SaveManner = 'asHeard' | 'finishedPiece';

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
