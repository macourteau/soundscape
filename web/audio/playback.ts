import type { PlayerReport } from './chunk-queue';
import type { Command, Opening, PageMessage, SessionMessage, Update } from './messages';
import playerUrl from './player.ts?worker&url';

export const SAMPLE_RATE = 48_000;

/** Time constant of volume changes and of the fade around a pause, in seconds. */
const FADE = 0.01;

/** What the page wants to hear about. */
export interface PlaybackListener {
  /** Things that happened in the session, about 200 ms before they are heard. */
  onUpdates?(updates: Update[]): void;
  /** Sent four times a second during playback, and at once when a gap begins. */
  onReport?(report: PlayerReport): void;
  /** The first audio is ready. */
  onStart?(opening: Opening): void;
  /** The timeline is not saved, or no longer. */
  onNotSaving?(reason: string): void;
  /** The session stopped working. */
  onFailure(reason: string): void;
}

/**
 * The page's side of playback: the session in its Worker, the player, volume and pause.
 *
 * Create it and call `play` directly in a click or key handler; browsers refuse sound otherwise.
 */
export class Playback {
  readonly #context = new AudioContext({ sampleRate: SAMPLE_RATE, latencyHint: 'playback' });
  readonly #volume = new GainNode(this.#context);
  readonly #fade = new GainNode(this.#context, { gain: 0 });
  readonly #worker: Worker;
  readonly #ready: Promise<void>;
  readonly #answers = new Map<number, { resolve: () => void; reject: (error: Error) => void }>();
  /** Moments of the timeline, each with the frame that plays it. Later ones have not been heard. */
  #moves: { frame: number; time: number }[] = [];
  #playedFrames = 0;
  /** Where the seek under way goes to. */
  #target: number | undefined;
  #lastId = 0;
  #playing = false;
  #failed = false;

  constructor(seed: number, listener: PlaybackListener, worker = createWorker()) {
    this.#worker = worker;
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
    return this.#playing;
  }

  /** The moment of the timeline that is heard, in samples. At most a quarter of a second old. */
  get position(): number {
    const heard = this.#moves.findLast(({ frame }) => frame <= this.#playedFrames);
    return heard ? heard.time + this.#playedFrames - heard.frame : 0;
  }

  async play(): Promise<void> {
    this.#playing = true;
    // Asked for before anything is awaited, while the click still counts.
    const running = this.#context.resume();
    await this.send({ setPaused: false });
    await this.#ready;
    await running;
    // Playback may have been paused while it was getting ready.
    if (this.playing) this.#fadeTo(1);
  }

  async pause(): Promise<void> {
    this.#playing = false;
    this.#fadeTo(0);
    await new Promise((resolve) => setTimeout(resolve, FADE * 5000));
    // Playback may have been resumed during the fade.
    if (!this.playing) await this.#suspend();
  }

  /** Moves playback to a moment, in samples. */
  seek(to: number): Promise<void> {
    return this.send({ seek: { to: Math.max(0, Math.round(to)), hidden: document.hidden } });
  }

  /** Moves playback back, counted from where a seek under way goes to. */
  seekBack(seconds: number): Promise<void> {
    return this.seek((this.#target ?? this.position) - seconds * SAMPLE_RATE);
  }

  /** Sets the master volume, from 0 to 1. */
  setVolume(volume: number): void {
    this.#volume.gain.setTargetAtTime(volume, this.#context.currentTime, FADE);
  }

  /** Sends a command to the session. Rejects with the reason if it is refused. */
  send(command: Command): Promise<void> {
    const id = ++this.#lastId;
    return new Promise((resolve, reject) => {
      this.#answers.set(id, { resolve, reject });
      this.#post({ type: 'command', id, command });
    });
  }

  async #suspend(): Promise<void> {
    await this.#context.suspend();
    // Only now can a seek move playback without being heard.
    if (!this.playing) await this.send({ setPaused: true });
  }

  #fadeTo(gain: number): void {
    this.#fade.gain.setTargetAtTime(gain, this.#context.currentTime, FADE);
  }

  /** Reports the first failure. Those that follow come from it. */
  #fail(reason: string, listener: PlaybackListener): void {
    if (this.#failed) return;
    this.#failed = true;
    console.error('Playback failed:', reason);
    for (const { reject } of this.#answers.values()) reject(new Error(reason));
    this.#answers.clear();
    listener.onFailure(reason);
  }

  /** Keeps what `position` and `seekBack` need. */
  #follow(update: Update): void {
    if (typeof update === 'string') return;
    if ('seek' in update) this.#target = update.seek?.target;
    if ('moved' in update) {
      const { frame, time, dropped } = update.moved;
      if (dropped) this.#playedFrames = frame;
      const heard = this.#moves.findLastIndex((move) => move.frame <= this.#playedFrames);
      this.#moves = [...this.#moves.slice(Math.max(0, heard)), { frame, time }];
    }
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
          case 'notSaving':
            listener.onNotSaving?.(data.reason);
            break;
          case 'done':
            this.#answers.get(data.id)?.resolve();
            this.#answers.delete(data.id);
            break;
          case 'refused':
            this.#answers.get(data.id)?.reject(new Error(data.reason));
            this.#answers.delete(data.id);
            break;
          case 'updates':
            for (const update of data.updates) this.#follow(update);
            listener.onUpdates?.(data.updates);
            break;
          case 'failed':
            this.#fail(data.reason, listener);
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
      this.#playedFrames = Math.max(this.#playedFrames, data.playedFrames);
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
