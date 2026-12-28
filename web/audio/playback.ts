import type { PlayerReport } from './chunk-queue';
import { ContextKeeper } from './context-keeper';
import type {
  Command,
  FinishedFile,
  Opening,
  PageMessage,
  PageRequest,
  SessionMessage,
  StretchRequest,
  Update,
} from './messages';
import playerUrl from './player.ts?worker&url';
import { Playhead } from './playhead';

export const SAMPLE_RATE = 48_000;

/** Time constant of volume changes, in seconds. */
const VOLUME_GLIDE = 0.01;

/** Time constant of the fades around a pause, in seconds. After five of them nothing is heard. */
const PAUSE_FADE = 0.15;

/** What the page wants to hear about. */
export interface PlaybackListener {
  /** Things that happened in the session, about 200 ms before they are heard. */
  onUpdates?(updates: Update[]): void;
  /** Sent four times a second during playback, and at once when a gap begins. */
  onReport?(report: PlayerReport): void;
  /** Playback can begin, at once or as soon as the sound of a saved timeline is prepared. */
  onStart?(opening: Opening): void;
  /** That sound is prepared. */
  onPrepared?(): void;
  /** The timeline is not saved, or no longer. */
  onNotSaving?(reason: string): void;
  /** The browser stopped the sound, and playback is paused. */
  onStopped?(): void;
  /** The session stopped working. The report, if there is one, is a replay file that leads there. */
  onFailure(reason: string, report?: FinishedFile): void;
}

interface Answer {
  resolve: (files: FinishedFile[]) => void;
  reject: (error: Error) => void;
}

/**
 * The page's side of playback: the session in its Worker, the player, volume and pause.
 *
 * The session starts at once. Call `play` directly in a click or key handler; browsers refuse
 * sound otherwise.
 */
export class Playback {
  readonly #context = new AudioContext({ sampleRate: SAMPLE_RATE, latencyHint: 'playback' });
  readonly #volume = new GainNode(this.#context);
  readonly #fade = new GainNode(this.#context, { gain: 0 });
  readonly #keeper: ContextKeeper;
  readonly #worker: Worker;
  readonly #ready: Promise<void>;
  readonly #answers = new Map<number, Answer>();
  readonly #head = new Playhead();
  #onSaving: ((percent: number) => void) | undefined;
  #onRecordingBroken: ((reason: string, files: FinishedFile[]) => void) | undefined;
  #lastId = 0;
  #failed = false;

  constructor(seed: number, listener: PlaybackListener, worker = createWorker()) {
    this.#worker = worker;
    this.#keeper = new ContextKeeper(this.#context, () => {
      this.#suspend().catch((error: unknown) => {
        console.warn('Cannot pause after the sound has stopped', error);
      });
      listener.onStopped?.();
    });
    // Where sound needs no click, the browser would start playing at once.
    void this.#context.suspend();
    this.#fade.connect(this.#volume).connect(this.#context.destination);
    this.#ready = this.#start(seed, listener);
    this.#ready.catch((error: unknown) => {
      this.#fail(String(error), listener);
    });
  }

  /** The audio context, for measuring the output. */
  get context(): AudioContext {
    return this.#context;
  }

  /** What the listener hears, for measuring the output. */
  get output(): AudioNode {
    return this.#volume;
  }

  get playing(): boolean {
    return this.#keeper.isWanted;
  }

  /** The moment of the timeline that is heard, in samples. At most a quarter of a second old. */
  get position(): number {
    return this.#head.position;
  }

  /** The moment that playback is going to, or the one that is heard. */
  get destination(): number {
    return this.#head.destination;
  }

  /** Frames of audio that were heard or dropped. As old as `position`. */
  get playedFrames(): number {
    return this.#head.playedFrames;
  }

  async play(): Promise<void> {
    // Asked for before anything is awaited, while the click still counts.
    const running = this.#keeper.start();
    await this.send({ setPaused: false });
    await this.#ready;
    await running;
    // Playback may have been paused while it was getting ready.
    if (this.playing) this.#fadeTo(1);
  }

  async pause(): Promise<void> {
    this.#keeper.end();
    this.#fadeTo(0);
    await new Promise((resolve) => setTimeout(resolve, PAUSE_FADE * 5000));
    // Playback may have been resumed during the fade.
    if (!this.playing) await this.#suspend();
  }

  /** Moves playback to a moment, in samples. */
  seek(to: number): Promise<void> {
    return this.send({ seek: { to: Math.max(0, Math.round(to)), hidden: document.hidden } });
  }

  /** Moves playback back, counted from where it is going. */
  seekBack(seconds: number): Promise<void> {
    return this.seek(this.destination - seconds * SAMPLE_RATE);
  }

  /** Sets the master volume, as a gain from 0 to 1. */
  setVolume(volume: number): void {
    this.#volume.gain.setTargetAtTime(volume, this.#context.currentTime, VOLUME_GLIDE);
  }

  /** Sends a command to the session. Rejects with the reason if it is refused. */
  async send(command: Command): Promise<void> {
    await this.#ask({ type: 'command', command });
  }

  /**
   * Saves a part of the timeline. Resolves with the file, which exists until the next one is saved,
   * or with none if it is cancelled. `onSaving` hears how much is done, in percent.
   */
  save(stretch: StretchRequest, onSaving: (percent: number) => void): Promise<FinishedFile[]> {
    this.#onSaving = onSaving;
    return this.#ask({ type: 'save', stretch });
  }

  async cancelSaving(): Promise<void> {
    await this.#ask({ type: 'cancelSaving' });
  }

  /** The recipe of the whole timeline, for the command line. */
  saveReplay(): Promise<FinishedFile[]> {
    return this.#ask({ type: 'replay' });
  }

  /**
   * Records what is heard from now on. The last recording has to be discarded first. If this one has
   * to end by itself, or its end cannot be written, `onBroken` receives the reason and what there is
   * of it.
   */
  async startRecording(onBroken: (reason: string, files: FinishedFile[]) => void): Promise<void> {
    this.#onRecordingBroken = onBroken;
    await this.#ask({ type: 'record', action: 'start' });
  }

  /** Ends the recording. Its files can be used until it is discarded. */
  stopRecording(): Promise<FinishedFile[]> {
    return this.#ask({ type: 'record', action: 'stop' });
  }

  async discardRecording(): Promise<void> {
    await this.#ask({ type: 'record', action: 'discard' });
  }

  #ask(request: PageRequest): Promise<FinishedFile[]> {
    const id = ++this.#lastId;
    return new Promise((resolve, reject) => {
      this.#answers.set(id, { resolve, reject });
      this.#post({ ...request, id });
    });
  }

  async #suspend(): Promise<void> {
    const isHeard = this.#context.state === 'running';
    const suspended = this.#context.suspend();
    if (isHeard) await suspended;
    else {
      // During an interruption the browser may never answer.
      suspended.catch((error: unknown) => {
        console.warn('Cannot suspend the audio context', error);
      });
    }
    if (this.playing) return;
    // Time stands still, so a fade would not get there, and the next one has to begin in silence.
    const { currentTime } = this.#context;
    this.#fade.gain.cancelScheduledValues(currentTime).setValueAtTime(0, currentTime);
    // Only now can a seek move playback without being heard.
    await this.send({ setPaused: true });
  }

  #fadeTo(gain: number): void {
    this.#fade.gain.setTargetAtTime(gain, this.#context.currentTime, PAUSE_FADE);
  }

  /** Ends the session, and with it the hold on its storage and its files. */
  end(): void {
    this.#worker.terminate();
  }

  /** Reports the first failure. Those that follow come from it. */
  #fail(reason: string, listener: PlaybackListener, report?: FinishedFile): void {
    if (this.#failed) return;
    this.#failed = true;
    this.#keeper.end();
    console.error('Playback failed:', reason);
    for (const { reject } of this.#answers.values()) reject(new Error(reason));
    this.#answers.clear();
    listener.onFailure(reason, report);
  }

  #post(message: PageMessage, transfer: Transferable[] = []): void {
    this.#worker.postMessage(message, transfer);
  }

  async #start(seed: number, listener: PlaybackListener): Promise<void> {
    const started = new Promise<void>((resolve, reject) => {
      this.#worker.addEventListener('error', (event) => {
        const reason = event.message || 'the session could not be loaded';
        this.#fail(reason, listener);
        reject(new Error(reason));
      });
      this.#worker.addEventListener('message', ({ data }: MessageEvent<SessionMessage>) => {
        switch (data.type) {
          case 'started':
            listener.onStart?.(data.opening);
            resolve();
            break;
          case 'prepared':
            listener.onPrepared?.();
            break;
          case 'notSaving':
            listener.onNotSaving?.(data.reason);
            break;
          case 'done':
            this.#answers.get(data.id)?.resolve(data.files);
            this.#answers.delete(data.id);
            break;
          case 'refused':
            this.#answers.get(data.id)?.reject(new Error(data.reason));
            this.#answers.delete(data.id);
            break;
          case 'updates':
            for (const update of data.updates) this.#head.follow(update);
            listener.onUpdates?.(data.updates);
            break;
          case 'saving':
            this.#onSaving?.(data.percent);
            break;
          case 'recordingBroken':
            this.#onRecordingBroken?.(data.reason, data.files);
            break;
          case 'failed':
            this.#fail(data.reason, listener, data.report);
            reject(new Error(data.reason));
            break;
        }
      });
    });

    const chunks = new MessageChannel();
    this.#post({ type: 'start', seed, player: chunks.port1 }, [chunks.port1]);
    await this.#context.audioWorklet.addModule(playerUrl);
    const player = new AudioWorkletNode(this.#context, 'soundscape-player', {
      numberOfInputs: 0,
      outputChannelCount: [2],
    });
    player.port.onmessage = ({ data }: MessageEvent<PlayerReport>) => {
      this.#head.advanceTo(data.playedFrames);
      listener.onReport?.(data);
    };
    player.onprocessorerror = () => {
      this.#fail('the player stopped working', listener);
    };
    player.port.postMessage(chunks.port2, [chunks.port2]);
    player.connect(this.#fade);
    await started;
  }
}

function createWorker(): Worker {
  return new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
}
