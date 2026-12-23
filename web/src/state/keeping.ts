import {
  type Extras,
  type SaveFormat,
  type SaveManner,
  SAMPLE_RATE,
} from '../session/sound';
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
  readonly recording = new Store<Recording | undefined>(undefined);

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
    return recording ? (this.#model.playedFrames - recording.startedAt) / SAMPLE_RATE : 0;
  }

  /** The parts of the timeline that are recorded, up to the present. */
  get parts(): readonly Part[] {
    const recording = this.recording.value;
    return recording ? partsUntil(recording, this.#model.playedFrames) : [];
  }

  /** Must be called directly in a click or key handler, because recording starts playback. */
  toggleRecording(): void {
    if (this.recording.value?.isRunning) this.#stop();
    else this.#start();
  }

  /** Offers the last few minutes to be saved. */
  selectRecent(): void {
    const to = this.#model.position;
    this.stretch.set({ from: Math.max(this.#model.drawn.start, to - FIRST_STRETCH), to });
  }

  save(format: SaveFormat): void {
    const part = this.stretch.value;
    if (!part) return;
    const length = duration(part.to - part.from);
    const stretch = {
      from: Math.round(part.from * SAMPLE_RATE),
      to: Math.round(part.to * SAMPLE_RATE),
    };
    this.stretch.set(undefined);
    this.#kept.say(`Exporting ${length} as ${format === 'midi' ? 'MIDI' : 'audio'}.`, [], true);
    this.#ask(async (extras) => {
      const name = await extras.saveStretch(stretch, format, this.manner.value);
      this.#kept.say(`Saved ${name}, ${length}.`);
    });
  }

  #start(): void {
    this.#ask(async (extras) => {
      await extras.startRecording();
      const { playedFrames, position } = this.#model;
      const parts = [{ from: position, to: position }];
      const recording = { startedAt: playedFrames, lastPartAt: playedFrames, parts };
      this.recording.set({ isRunning: true, ...recording });
      this.#kept.say('Recording what you hear.');
    });
    if (!this.#model.playing.value) this.#model.toggle();
  }

  #stop(): void {
    const length = duration(this.recorded);
    this.recording.update((recording) => {
      return recording && { ...recording, parts: this.parts, isRunning: false };
    });
    this.#ask(async (extras) => {
      await extras.stopRecording();
      const download = () => {
        this.#ask(async (extras) => {
          await extras.downloadRecording();
          this.#kept.say('Saved the recording.');
        });
      };
      const discard = () => {
        this.recording.set(undefined);
        this.#ask((extras) => extras.discardRecording());
        this.#kept.say('Recording discarded.');
      };
      const actions = [
        { label: 'Download', run: download },
        { label: 'Discard', run: discard },
      ] as const;
      this.#kept.say(`Recorded ${length}.`, actions, true);
    });
  }

  /** A recording goes on when playback moves to another moment. */
  #jump(frame: number, to: number): void {
    this.recording.update((recording) => {
      if (!recording?.isRunning) return recording;
      const parts = [...partsUntil(recording, frame), { from: to, to }];
      return { ...recording, lastPartAt: frame, parts };
    });
  }

  #ask(request: (extras: Extras) => Promise<void>): void {
    const { extras } = this.#model;
    if (!extras) return;
    request(extras).catch((error: unknown) => {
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
