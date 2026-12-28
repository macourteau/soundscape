import type { Command, Opening, SampleTime, StretchRequest, Update } from '../../audio/messages';
import type { Settings } from '../../audio/storage';

export const SAMPLE_RATE = 48_000;

/** Playback and its session, as the page sees them. */
export interface Sound {
  /** Call it directly in a click or key handler; browsers refuse sound otherwise. */
  play(): Promise<void>;
  pause(): Promise<void>;
  /** Sets the master volume, as a gain from 0 to 1. */
  setVolume(volume: number): void;
  /** Rejects with the reason if the command is refused. */
  send(command: Command): Promise<void>;
  /** The moment of the timeline that is heard. */
  readonly position: SampleTime;
  /** Where playback is going: to the end of a seek under way, or nowhere else than it is. */
  readonly destination: SampleTime;
  /** Frames of audio that were heard, wherever on the timeline. */
  readonly playedFrames: number;
  /**
   * Ends everything and forgets the saved timeline, so that the page begins another one when it is
   * opened again: with these settings, or with those that were saved.
   */
  forget(settings?: Settings): Promise<void>;
  readonly files: Files;
}

/** Why the sound stopped working. */
export interface Failure {
  reason: string;
  /**
   * Saves a replay file that leads to the failure. Returns its name. Missing if the timeline could
   * not be read.
   */
  saveReport?: () => Promise<string>;
}

/** What the page wants to hear about. */
export interface SoundListener {
  /** Things that happened, about 200 ms before they are heard. */
  onUpdates(updates: Update[]): void;
  /** Playback can begin, at once or as soon as the sound of a saved timeline is prepared. */
  onStart(opening: Opening): void;
  /** That sound is prepared. */
  onPrepared(): void;
  /** The timeline is not saved, or no longer, for this reason. */
  onNotSaving(reason: string): void;
  /** The audio device stopped the sound, and playback is paused. */
  onStopped(): void;
  /** The session stopped working. */
  onFailure(failure: Failure): void;
}

export type StartSound = (listener: SoundListener) => Sound;

/** Recording, and saving what was heard already. Each request may be refused. */
export interface Files {
  /**
   * Starts to record what is heard. The last recording has to be discarded first. If this one has to
   * end by itself, or its end cannot be written, `onBroken` hears why. What there is of it is kept.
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
  /**
   * Saves the recipe of the whole timeline, which the command line can render. Resolves with the
   * name of the file.
   */
  saveReplay(): Promise<string>;
}
