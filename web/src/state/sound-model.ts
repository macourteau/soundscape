import type { Command, ControlChange, Opening, Update } from '../../audio/messages';
import {
  type Failure,
  type Files,
  SAMPLE_RATE,
  type Sound,
  type StartSound,
} from '../session/sound';
import { readStored, store } from '../storage';
import { ControlSender } from './command-sender';
import { allChanges, controlName, type Controls, middle } from './controls';
import { Hearing } from './heard';
import { type LevelCurve, levelCurve } from './levels';
import { type ChangeMark, changeMarks } from './marks';
import { isSameMoment, type Moment, momentAt } from './moment';
import { type Score, scoreOf } from './score';
import { follow, type News, type SessionState, SILENCE, wish } from './session-state';
import { Store } from './store';
import { allEvents, type TimedChange } from './timeline';

const DEFAULT_VOLUME = 0.6;

/** The name under which the place of the volume slider is stored. */
const VOLUME = 'volume-slider';

/** What the page knows about the sound, and the ways to change it. */
export class SoundModel {
  /** What the session has told, at the time it is heard. */
  readonly session = new Store<SessionState>(SILENCE);
  readonly moment = new Store<Moment | undefined>(undefined);
  readonly playing = new Store(false);
  /** Whether there is a timeline to look at. */
  readonly hasBegun = new Store(false);
  /** The place of the volume slider, from 0 to 1. */
  readonly volume = new Store(storedVolume() ?? DEFAULT_VOLUME);
  /** Whether the audio device stopped the sound since the listener pressed play. */
  readonly isStopped = new Store(false);
  /** Why the sound stopped working. */
  readonly failure = new Store<Failure | undefined>(undefined);
  /** Where the timeline comes from, once the session has started. */
  readonly opening = new Store<Opening | undefined>(undefined);
  /** Whether nothing can be heard yet, because the sound of a saved timeline is being prepared. */
  readonly isPreparing = new Store(false);
  /** Why the timeline is not saved. */
  readonly notSaving = new Store<string | undefined>(undefined);

  readonly #sound: Sound;
  readonly #hearing = new Hearing();
  readonly #sender: ControlSender;
  readonly #listeners = new Set<(news: News) => void>();
  /** Keys and modes that were picked, for as long as the timeline does not show them yet. */
  #picks: TimedChange[] = [];
  #lastCommand = 0;
  #drawn: Drawn | undefined;

  constructor(start: StartSound) {
    this.#sender = new ControlSender((command, change) => {
      this.#deliver(command, { setControl: change }).catch(() => undefined);
    });
    this.#sound = start({
      onUpdates: (updates) => {
        this.#receive(updates);
      },
      onStart: (opening) => {
        this.isPreparing.set(opening === 'continued');
        this.opening.set(opening);
      },
      onPrepared: () => {
        this.isPreparing.set(false);
      },
      onNotSaving: (reason) => {
        this.notSaving.set(reason);
      },
      onStopped: () => {
        this.playing.set(false);
        this.isStopped.set(true);
      },
      onFailure: (failure) => {
        this.#fail(failure);
      },
    });
    this.#sound.setVolume(gain(this.volume.value));
  }

  get files(): Files {
    return this.#sound.files;
  }

  /** The moment that is heard, in seconds of the timeline. */
  get position(): number {
    return this.#sound.position / SAMPLE_RATE;
  }

  /** The moment that playback is going to, in seconds. */
  get destination(): number {
    return this.#sound.destination / SAMPLE_RATE;
  }

  /** Frames that were heard, wherever on the timeline. */
  get playedFrames(): number {
    return this.#sound.playedFrames;
  }

  /** The timeline in the form that is drawn and described. */
  get drawn(): Drawn {
    const { timeline, controls } = this.session.value;
    if (this.#drawn?.timeline !== timeline || this.#drawn.controls !== controls) {
      this.#drawn = new Drawn(timeline, controls);
    }
    return this.#drawn;
  }

  /** Calls back for everything that is heard, once the state includes it. Returns a function that ends it. */
  onHeard(listener: (news: News) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Must be called directly in a click or key handler. */
  toggle(): void {
    if (this.playing.value) {
      this.playing.set(false);
      this.#sound.pause().catch(this.#reportFailure);
    } else {
      this.playing.set(true);
      this.isStopped.set(false);
      this.hasBegun.set(true);
      this.#sound.play().catch(this.#reportFailure);
    }
  }

  setVolume(volume: number): void {
    this.volume.set(volume);
    this.#sound.setVolume(gain(volume));
    store(VOLUME, volume);
  }

  setControl(change: ControlChange): void {
    const command = ++this.#lastCommand;
    this.session.update((state) => wish(state, command, change));
    if ('key' in change || 'mode' in change) {
      const others = this.#picks.filter((pick) => controlName(pick.change) !== controlName(change));
      this.#picks = [...others, { time: this.position * SAMPLE_RATE, change }];
      this.catchUp();
    }
    this.#sender.change(command, change);
  }

  /** Rejects with the reason if the session refuses the command. */
  send(command: Command): Promise<void> {
    this.#sender.flush();
    return this.#deliver(++this.#lastCommand, command);
  }

  /** Forgets the timeline. The page begins another one with the same settings when it is reloaded. */
  async forget(): Promise<void> {
    const { controls, scene } = this.session.value;
    await this.#sound.forget(
      controls && { controls: allChanges(controls), scene: scene?.name ?? undefined },
    );
  }

  /** Brings the state up to what is heard now. */
  catchUp(): void {
    const heard = this.#hearing.take(this.#sound.playedFrames, this.playing.value);
    this.session.update((state) => heard.reduce(follow, state));
    if (this.position > 0) this.hasBegun.set(true);
    this.#updateMoment();
    for (const news of heard) for (const listener of this.#listeners) listener(news);
  }

  #receive(updates: Update[]): void {
    for (const update of updates) {
      if ('seek' in update) {
        // About what the listener asked for, not about what is heard.
        this.session.update((state) => follow(state, update));
        for (const listener of this.#listeners) listener(update);
      } else {
        this.#hearing.add(update, this.#sound.playedFrames);
      }
    }
    this.catchUp();
  }

  async #deliver(number: number, command: Command): Promise<void> {
    const answered: News = { answered: number };
    try {
      await this.#sound.send(command);
      // The control keeps the listener's value until the session's own one is heard.
      this.#hearing.add(answered, this.#sound.playedFrames);
      this.catchUp();
    } catch (error) {
      console.warn('Refused', command, error);
      this.session.update((state) => follow(state, answered));
      throw error;
    }
  }

  #updateMoment(): void {
    const { controls, timeline } = this.session.value;
    if (!controls) return;
    const changes = [...timeline.changes, ...this.#picks];
    const moment = momentAt(this.drawn.score, changes, controls, this.position);
    if (!isSameMoment(moment, this.moment.value)) this.moment.set(moment);
  }

  readonly #reportFailure = (error: unknown): void => {
    this.#fail({ reason: error instanceof Error ? error.message : String(error) });
  };

  /** Keeps the first failure. Those that follow come from it. */
  #fail(failure: Failure): void {
    this.playing.set(false);
    this.failure.update((first) => first ?? failure);
  }
}

/** What is derived from one state of the timeline, each part when it is first needed. */
export class Drawn {
  readonly timeline: SessionState['timeline'];
  readonly controls: Controls | undefined;
  /** Where the known timeline starts, in seconds. */
  readonly start: number;
  #score: Score | undefined;
  #marks: ChangeMark[] | undefined;
  #levels: LevelCurve | undefined;

  constructor(timeline: SessionState['timeline'], controls: Controls | undefined) {
    this.timeline = timeline;
    this.controls = controls;
    this.start = (timeline.levels[0]?.time ?? 0) / SAMPLE_RATE;
  }

  get score(): Score {
    return (this.#score ??= scoreOf(allEvents(this.timeline)));
  }

  get marks(): ChangeMark[] {
    return (this.#marks ??= changeMarks(this.timeline.changes, this.timeline.pressed));
  }

  get levels(): LevelCurve {
    const level = this.controls?.level;
    return (this.#levels ??= levelCurve(this.timeline.levels, (element) => {
      return level ? middle(level[element]) : 0;
    }));
  }
}

/** The square makes the slider feel even: half is 12 dB down. */
function gain(volume: number): number {
  return volume * volume;
}

function storedVolume(): number | undefined {
  const volume = readStored(VOLUME, isVolume);
  if (volume !== undefined) return volume;
  // 'volume' holds a plain gain, chosen for sound 6 dB quieter. It stays as loud as it was.
  const plain = readStored('volume', isVolume);
  return plain === undefined ? undefined : Math.sqrt(plain / 2);
}

function isVolume(value: unknown): value is number {
  return typeof value === 'number' && value >= 0 && value <= 1;
}
