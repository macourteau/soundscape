import type { SaveFormat, SaveManner } from '../../audio/messages';
import { SAMPLE_RATE } from '../session/sound';
import { capital, duration } from '../words';
import type { NoticePlace } from './notices';
import type { SoundModel } from './sound-model';
import { Store } from './store';

/** A part of the timeline, in seconds. */
export interface Part {
  from: number;
  to: number;
}

/** What is being recorded, or was recorded last. */
export interface Recording {
  isRunning: boolean;
  /** Frames that had been played when it began, and when its last part began. */
  startedAt: number;
  lastPartAt: number;
  /** The same for when it ended. */
  endedAt: number | undefined;
  /** The parts of the timeline that it holds. The last one grows while it runs. */
  parts: readonly Part[];
}

/** Length of the stretch that is offered first. */
const FIRST_STRETCH = 300;

/** The shortest stretch that can be saved. */
export const SHORTEST_STRETCH = 5;

/** Recording, and saving what was heard already. */
export class Keeping {
  /** The part of the timeline that is about to be saved. */
  readonly stretch = new Store<Part | undefined>(undefined);
  readonly manner = new Store<SaveManner>('asHeard');
  /** How much of a stretch is saved, in percent, while that goes on. */
  readonly saving = new Store<number | undefined>(undefined);
  readonly recording = new Store<Recording | undefined>(undefined);
  /** Whether the recording is about to begin or to end. */
  #isTurning = false;

  readonly #model: SoundModel;
  readonly #kept: NoticePlace;

  constructor(model: SoundModel, kept: NoticePlace) {
    this.#model = model;
    this.#kept = kept;
    model.onHeard((news) => {
      if (news !== 'seekFailed' && 'moved' in news) {
        this.#jump(news.moved.frame, news.moved.time / SAMPLE_RATE);
      }
    });
  }

  /** Seconds recorded so far. */
  get recorded(): number {
    const recording = this.recording.value;
    if (!recording) return 0;
    const end = recording.endedAt ?? this.#model.playedFrames;
    return (end - recording.startedAt) / SAMPLE_RATE;
  }

  /** Whether something recorded would be lost with the page. */
  get isUnsaved(): boolean {
    return this.#isTurning || this.recording.value?.isRunning === true || this.#kept.isAsking;
  }

  /** The parts of the timeline that are recorded, up to the present. */
  get parts(): readonly Part[] {
    const recording = this.recording.value;
    return recording ? partsUntil(recording, this.#model.playedFrames) : [];
  }

  /** Must be called directly in a click or key handler, because recording starts playback. */
  toggleRecording(): void {
    if (this.#isTurning) return;
    if (this.recording.value?.isRunning) this.#turn(() => this.#stop());
    // Hours of sound must not be lost to a press of this button.
    else if (this.#kept.isAsking) this.#offerRecording('Keep the last one?');
    else {
      this.#turn(() => this.#start());
      if (!this.#model.playing.value) this.#model.toggle();
    }
  }

  /** Offers the last few minutes to be saved, or what came next where playback is near the start. */
  selectRecent(): void {
    const { position, drawn } = this.#model;
    const to = Math.max(position, drawn.start + SHORTEST_STRETCH);
    if (to > Math.max(position, drawn.timeline.end / SAMPLE_RATE)) {
      this.#kept.say('There is too little to save yet.');
      return;
    }
    this.select({ from: Math.max(drawn.start, to - FIRST_STRETCH), to });
  }

  /** Offers a part to be saved, unless another one is being saved. */
  select(part: Part): void {
    if (this.saving.value === undefined) this.stretch.set(part);
  }

  save(format: SaveFormat): void {
    const part = this.stretch.value;
    if (!part) return;
    const length = duration(part.to - part.from);
    const stretch = {
      from: Math.round(part.from * SAMPLE_RATE),
      to: Math.round(part.to * SAMPLE_RATE),
      ...{ format, manner: this.manner.value },
    };
    this.stretch.set(undefined);
    this.saving.set(0);
    this.#kept.say(`Exporting ${length} as ${format === 'midi' ? 'MIDI' : 'audio'}.`, [], true);
    const onProgress = (percent: number) => {
      this.saving.set(percent);
    };
    this.#try(async () => {
      try {
        const name = await this.#model.files.saveStretch(stretch, onProgress);
        this.#kept.say(name ? `Saved ${name}, ${length}.` : 'Nothing was saved.');
      } finally {
        this.saving.set(undefined);
      }
    });
  }

  /** Saves the recipe of the whole timeline, whatever part is offered. */
  saveReplay(): void {
    this.stretch.set(undefined);
    this.#try(async () => {
      const name = await this.#model.files.saveReplay();
      this.#kept.say(`Saved ${name}, for the whole timeline.`);
    });
  }

  cancelSaving(): void {
    this.#try(() => this.#model.files.cancelSaving());
  }

  async #start(): Promise<void> {
    await this.#model.files.startRecording((reason) => {
      this.#end();
      this.#offerRecording(`Ended at ${duration(this.recorded)}.`);
      // The offer comes back after it.
      this.#kept.say(`${capital(reason)}.`);
    });
    const { playedFrames, position } = this.#model;
    const parts = [{ from: position, to: position }];
    const recording = { startedAt: playedFrames, lastPartAt: playedFrames, parts };
    this.recording.set({ isRunning: true, endedAt: undefined, ...recording });
    this.#kept.say('Recording what you hear.');
  }

  async #stop(): Promise<void> {
    this.#end();
    try {
      await this.#model.files.stopRecording();
    } finally {
      // If something went wrong, what there is of it may be on offer already.
      if (!this.#kept.isAsking) this.#offerRecording(`Recorded ${duration(this.recorded)}.`);
    }
  }

  #end(): void {
    this.recording.update((recording) => {
      const endedAt = this.#model.playedFrames;
      return recording && { ...recording, parts: this.parts, endedAt, isRunning: false };
    });
  }

  /**
   * Offers the last recording until it is discarded. A download does not end that, because the
   * browser does not tell whether it was cancelled or blocked.
   */
  #offerRecording(text: string): void {
    const { files } = this.#model;
    const download = () => {
      this.#offerRecording('Did the file arrive?');
      this.#try(() => files.downloadRecording());
    };
    const discard = () => {
      this.#kept.settle();
      this.recording.set(undefined);
      this.#try(() => files.discardRecording());
      this.#kept.say('Recording discarded.');
    };
    this.#kept.ask(text, [
      { label: 'Download', run: download },
      { label: 'Discard', run: discard },
    ]);
  }

  /** A recording goes on when playback moves to another moment. */
  #jump(frame: number, to: number): void {
    this.recording.update((recording) => {
      if (!recording?.isRunning) return recording;
      const parts = [...partsUntil(recording, frame), { from: to, to }];
      return { ...recording, lastPartAt: frame, parts };
    });
  }

  /** Begins or ends the recording. Until that is done, nothing else may do so. */
  #turn(turn: () => Promise<void>): void {
    this.#isTurning = true;
    this.#try(async () => {
      try {
        await turn();
      } finally {
        this.#isTurning = false;
      }
    });
  }

  /** Does something for the listener, and says why if it fails. */
  #try(request: () => Promise<void>): void {
    request().catch((error: unknown) => {
      this.#kept.say(`${capital((error as Error).message)}.`);
    });
  }
}

/** The parts of a recording when this many frames have been played. */
function partsUntil({ isRunning, parts, lastPartAt }: Recording, frame: number): readonly Part[] {
  const last = parts.at(-1);
  if (!isRunning || !last) return parts;
  const length = Math.max(0, frame - lastPartAt) / SAMPLE_RATE;
  return [...parts.slice(0, -1), { ...last, to: last.from + length }];
}
