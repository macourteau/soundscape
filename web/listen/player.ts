import { ContextKeeper } from '../audio/context-keeper.ts';
import type { MixerReport, Wish } from './mixer.ts';
import type { MixerRequest } from './mixer-messages.ts';
import mixerUrl from './mixer-worklet.ts?worker&url';
import { PreparedBlock, tapeOf, VersionError } from './prepared-block.ts';
import type { ServedBlock, View } from './session.ts';
import { QUANTA_PER_SECOND, SAMPLE_RATE } from './time.ts';

/** Seconds of the stretch that repeats. */
export const LOOP_SECONDS = 10;

/** Time constant of volume changes, in seconds. */
const VOLUME_GLIDE = 0.01;

export interface PlayerState {
  /** Which block of the session is open. */
  block: number;
  playing: boolean;
  version: number;
  view: View;
  mono: boolean;
  loops: boolean;
  /** Seconds from the start of the block. */
  position: number;
  /** How much is computed of what has to be ready before the first sound, from 0 to 1. */
  prepared: number;
  /** Why the block cannot be played. */
  failure: { version: number | undefined; reason: string } | undefined;
  /** Seconds that were ready ahead on every tape at the worst moment since the block was opened. */
  lowestReserve: number | undefined;
  /** How many times faster than it plays the slowest engine has computed. */
  speed: number | undefined;
  /** Times that the sound stopped because nothing was ready, and for how many seconds in all. */
  gaps: number;
  missing: number;
  /** Samples that were too loud and cut off. */
  clipped: number;
}

/**
 * Plays the blocks of a session: the versions of one in lockstep, one of them heard, and the next
 * block prepared in the background.
 */
export class ListeningPlayer {
  readonly #blocks: ServedBlock[];
  readonly #context = new AudioContext({ sampleRate: SAMPLE_RATE, latencyHint: 'playback' });
  readonly #volume = new GainNode(this.#context);
  readonly #keeper: ContextKeeper;
  readonly #mixer: Promise<AudioWorkletNode>;
  readonly #listeners = new Set<() => void>();
  /** The gains of each block, measured once, so that a block always has the same. */
  readonly #gains = new Map<ServedBlock, number[]>();
  #open: PreparedBlock | undefined;
  #next: PreparedBlock | undefined;
  #wish: Wish = { playing: false, tape: 0, mono: false, loop: undefined };
  #state: PlayerState = {
    block: 0,
    playing: false,
    version: 0,
    view: 'mix',
    mono: false,
    loops: false,
    position: 0,
    prepared: 0,
    failure: undefined,
    lowestReserve: undefined,
    speed: undefined,
    gaps: 0,
    missing: 0,
    clipped: 0,
  };

  constructor(blocks: ServedBlock[]) {
    this.#blocks = blocks;
    this.#keeper = new ContextKeeper(this.#context, () => {
      console.warn('The browser stopped the sound');
      this.#setPlaying(false);
    });
    this.#volume.connect(this.#context.destination);
    this.#mixer = this.#createMixer();
    this.#mixer.catch((error: unknown) => {
      this.#fail(error);
    });
  }

  get state(): PlayerState {
    return this.#state;
  }

  /** What the listener hears, for measuring the output. */
  get output(): AudioNode {
    return this.#volume;
  }

  /** The block that is open, for measuring what its engines compute. */
  get open(): PreparedBlock | undefined {
    return this.#open;
  }

  /** Calls this whenever the state is another one. Returns a function that ends it. */
  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Opens a block at its start. The version heard first is this one. */
  openBlock(index: number, version: number): void {
    const block = this.#blocks[index];
    if (!block) return;
    this.#update({ block: index, version, view: block.view });
    void this.#prepare(block, 0);
  }

  /** Call it directly in a click or key handler. Browsers refuse sound otherwise. */
  toggle(): void {
    if (this.#state.playing) this.#keeper.end();
    else void this.#keeper.start();
    this.#setPlaying(!this.#state.playing);
  }

  choose(version: number): void {
    this.#update({ version });
    this.#sendWish();
  }

  setView(view: View): void {
    this.#update({ view });
    this.#sendWish();
  }

  setMono(mono: boolean): void {
    this.#update({ mono });
    this.#sendWish();
  }

  /** Repeats the seconds that follow, or stops repeating. */
  toggleLoop(): void {
    const from = this.#open?.clock.position;
    if (from === undefined) return;
    const to = from + LOOP_SECONDS * QUANTA_PER_SECOND;
    this.#setLoop(this.#wish.loop ? undefined : { from, to });
  }

  /** Moves by some seconds. This ends a repeat. */
  jump(seconds: number): void {
    if (this.#open) this.#jumpTo(this.#open.clock.position + seconds * QUANTA_PER_SECOND);
  }

  jumpToStart(): void {
    this.#jumpTo(0);
  }

  /** Sets the volume, as a gain from 0 to 1. */
  setVolume(volume: number): void {
    this.#volume.gain.setTargetAtTime(volume, this.#context.currentTime, VOLUME_GLIDE);
  }

  #jumpTo(quantum: number): void {
    if (!this.#open) return;
    this.#setLoop(undefined);
    const to = Math.max(0, quantum);
    if (this.#open.reaches(to)) this.#post({ type: 'jump', to });
    // So far back that no tape holds it any more: the engines play up to there again.
    else void this.#prepare(this.#open.block, to);
  }

  #setPlaying(playing: boolean): void {
    this.#wish = { ...this.#wish, playing };
    this.#update({ playing });
    this.#sendWish();
  }

  #setLoop(loop: Wish['loop']): void {
    this.#wish = { ...this.#wish, loop };
    this.#update({ loops: loop !== undefined });
    this.#sendWish();
  }

  #sendWish(): void {
    const { block, version, view, mono } = this.#state;
    const open = this.#blocks[block];
    if (!open) return;
    this.#wish = { ...this.#wish, tape: tapeOf(open, version, view), mono };
    this.#post({ type: 'wish', wish: this.#wish });
  }

  async #prepare(block: ServedBlock, first: number): Promise<void> {
    this.#open?.close();
    this.#post({ type: 'load', deck: undefined });
    const isNext = this.#next?.block === block && first === 0;
    const open = isNext && this.#next ? this.#next : this.#startOf(block, first);
    if (isNext) this.#next = undefined;
    this.#open = open;
    this.#setLoop(undefined);
    this.#update({ failure: undefined, lowestReserve: undefined, speed: undefined });
    this.#follow();
    // Shows progress until the mixer reports, which it does while the audio context runs.
    const watch = setInterval(() => {
      this.#follow();
    }, 100);
    try {
      const gains = await open.ready;
      this.#gains.set(block, gains);
      if (this.#open !== open) return;
      this.#sendWish();
      this.#post({ type: 'load', deck: open.deck(gains) });
      this.#update({ speed: open.speed });
      this.#prepareNext();
    } catch (error) {
      if (this.#open === open) this.#fail(error);
    } finally {
      clearInterval(watch);
      if (this.#open === open) this.#follow();
    }
  }

  /** Prepares the block after this one, so that going on to it takes no time. */
  #prepareNext(): void {
    const next = this.#blocks[this.#state.block + 1];
    if (this.#next && this.#next.block === next) return;
    this.#next?.close();
    this.#next = next && this.#startOf(next, 0);
  }

  #startOf(block: ServedBlock, first: number): PreparedBlock {
    return new PreparedBlock(block, first, this.#gains.get(block));
  }

  #follow(report?: MixerReport): void {
    const open = this.#open;
    if (!open) return;
    const position = open.clock.position / QUANTA_PER_SECOND;
    this.#update({ position, prepared: open.progress });
    if (!report) return;
    const { lowestReserve, gaps, missing, clipped } = report;
    if (gaps > this.#state.gaps) console.warn('Playback had to wait for an engine');
    const reserves = [this.#state.lowestReserve ?? Infinity, lowestReserve / QUANTA_PER_SECOND];
    const lowest = Math.min(...reserves);
    this.#update({
      gaps,
      missing: missing / QUANTA_PER_SECOND,
      clipped,
      lowestReserve: Number.isFinite(lowest) ? lowest : undefined,
    });
  }

  #fail(error: unknown): void {
    console.error('Playback failed:', error);
    const version = error instanceof VersionError ? error.version : undefined;
    const reason = error instanceof Error ? error.message : String(error);
    this.#update({ failure: { version, reason } });
  }

  #update(change: Partial<PlayerState>): void {
    this.#state = { ...this.#state, ...change };
    for (const listener of this.#listeners) listener();
  }

  #post(request: MixerRequest): void {
    // Requests wait for the mixer in order. If it cannot start, that is reported once.
    this.#mixer.then(
      (mixer) => {
        mixer.port.postMessage(request);
      },
      () => undefined,
    );
  }

  async #createMixer(): Promise<AudioWorkletNode> {
    await this.#context.audioWorklet.addModule(mixerUrl);
    const mixer = new AudioWorkletNode(this.#context, 'listening-mixer', {
      numberOfInputs: 0,
      outputChannelCount: [2],
    });
    mixer.port.onmessage = ({ data }: MessageEvent<MixerReport>) => {
      this.#follow(data);
    };
    mixer.onprocessorerror = () => {
      this.#fail(new Error('the mixer stopped working'));
    };
    mixer.connect(this.#volume);
    return mixer;
  }
}
