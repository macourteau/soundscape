import type { FinishedFile } from './messages';
import { type Folder, LiveRecording } from './wasm/soundscape_wasm';

/** What a recorder needs of `FileStorage`. */
interface Files {
  createFolder: () => Promise<Place>;
}

/** Where one recording is written. */
interface Place extends Folder {
  finish: () => Promise<FinishedFile[]>;
  remove: () => Promise<void>;
}

/** Records what the player has played. Playback goes on whatever happens here. */
export class Recorder {
  readonly #files: Promise<Files>;
  readonly #onBroken: (reason: unknown, files: FinishedFile[]) => void;
  /** The place of the current recording, or of the last one until it is discarded. */
  #folder: Place | undefined;
  #recording: LiveRecording | undefined;

  /** `onBroken` receives what there is of a recording that is not complete. */
  constructor(
    files: Promise<Files>,
    onBroken: (reason: unknown, files: FinishedFile[]) => void,
  ) {
    this.#files = files;
    this.#onBroken = onBroken;
  }

  /** Starts a recording. The last one has to be discarded first. */
  async start(): Promise<void> {
    if (this.#recording) throw new Error('a recording is running already');
    if (this.#folder) throw new Error('the last recording is not discarded yet');
    const folder = await (await this.#files).createFolder();
    this.#recording = new LiveRecording(folder);
    this.#folder = folder;
  }

  /** Takes in a chunk that was played. */
  hear(chunk: Float32Array): void {
    try {
      this.#recording?.add(chunk);
    } catch (error) {
      this.breakOff(error);
    }
  }

  /** Playback has moved while it was paused. */
  cut(): void {
    this.#recording?.cut();
  }

  /** Ends the recording. Its files exist until it is discarded. */
  async stop(): Promise<FinishedFile[]> {
    const recording = this.#recording;
    if (!recording || !this.#folder) throw new Error('no recording is running');
    this.#recording = undefined;
    let missing: Error | undefined;
    try {
      recording.finish();
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      missing = new Error(`the end of the recording is missing: ${reason}`, { cause: error });
      console.error(missing);
    }
    const files = await this.#folder.finish();
    if (missing) this.#onBroken(missing, files);
    return files;
  }

  /** Ends a recording that cannot go on. What was written until then can still be used. */
  breakOff(reason: unknown): void {
    if (!this.#recording) return;
    console.error('The recording has ended', reason);
    try {
      this.#recording.free();
    } catch (error) {
      // After a failure of the engine. The files can be read up to a few seconds before it.
      console.warn('The end of the recording is missing', error);
    }
    this.#recording = undefined;
    this.#folder?.finish().then(
      (files) => {
        this.#onBroken(reason, files);
      },
      (error: unknown) => {
        console.error('The recording is lost', error);
        this.#onBroken(reason, []);
      },
    );
  }

  async discard(): Promise<void> {
    if (this.#recording) throw new Error('the recording is still running');
    const folder = this.#folder;
    this.#folder = undefined;
    await folder?.remove();
  }
}
