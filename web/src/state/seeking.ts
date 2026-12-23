import type { SeekChoice } from '../../audio/messages';
import { SAMPLE_RATE } from '../session/sound';
import { duration } from '../words';
import type { NoticePlace } from './notices';
import type { News } from './session-state';
import type { SoundModel } from './sound-model';
import { Store } from './store';

/** What was asked for, in seconds. */
export interface AskedSeek {
  from: number;
  to: number;
}

/** A seek shorter than this would not be noticed. */
const SHORTEST = 2;

const WITH_SETTINGS: Record<SeekChoice, string> = {
  replayChanges: '',
  keepCurrent: ', with your current settings',
  restoreEarlier: ', with the settings from then',
};

/** Moving playback along the timeline, with what the page says about it. */
export class Seeking {
  /** The seek that the listener asked for last. */
  readonly asked = new Store<AskedSeek | undefined>(undefined);
  /** Whether the listener has seen the offer that follows a seek in a hidden tab. */
  readonly isOfferSettled = new Store(false);

  readonly #model: SoundModel;
  readonly #said: NoticePlace;
  #choice: SeekChoice = 'replayChanges';
  #isUnderWay = false;
  #returns = false;
  #hasOffer = false;

  constructor(model: SoundModel, said: NoticePlace) {
    this.#model = model;
    this.#said = said;
    model.onHeard((news) => {
      this.#follow(news);
    });
  }

  /** The closest moment that a seek can go to, in seconds. */
  reachable(seconds: number): number {
    const { reach, offer } = this.#model.session.value;
    const latest = Math.max(this.#model.position, (offer?.origin ?? 0) / SAMPLE_RATE);
    return Math.min(Math.max(seconds, (reach?.earliest ?? 0) / SAMPLE_RATE), latest);
  }

  /** Goes back from the present, or from where a seek under way leads. */
  back(seconds: number): void {
    const target = this.#model.session.value.seek?.target;
    const from = target === undefined ? this.#model.position : target / SAMPLE_RATE;
    this.to(from - seconds);
  }

  to(seconds: number): void {
    const from = this.#model.position;
    const to = this.reachable(seconds);
    if (Math.abs(to - from) < SHORTEST) return;
    this.asked.set({ from, to });
    this.isOfferSettled.set(false);
    this.#choice = 'replayChanges';
    this.#isUnderWay = true;
    this.#returns = false;
    const command = { to: Math.round(to * SAMPLE_RATE), hidden: document.hidden };
    this.#send({ seek: command });
  }

  /** Answers the question that a seek asked. */
  choose(choice: SeekChoice): void {
    this.#choice = choice;
    this.#send({ choose: choice });
  }

  /** Chooses differently after a seek in a hidden tab. */
  chooseLate(choice: SeekChoice): void {
    this.isOfferSettled.set(true);
    this.#send({ choose: choice });
    if (choice === 'keepCurrent') this.#said.say('Using the settings from before.');
    if (choice === 'restoreEarlier') this.#said.say('Holding the settings from then.');
  }

  cancel(): void {
    this.#isUnderWay = false;
    this.#send('cancelSeek');
  }

  goHome(): void {
    this.isOfferSettled.set(true);
    this.#returns = true;
    this.#send('return');
  }

  #send(command: Parameters<SoundModel['send']>[0]): void {
    this.#model.send(command).catch((error: unknown) => {
      this.#said.say(`That did not work: ${(error as Error).message}.`);
    });
  }

  #follow(news: News): void {
    if (news === 'seekFailed') {
      this.#said.say('That moment can no longer be reached.');
      return;
    }
    const asked = this.asked.value;
    if ('moved' in news && this.#returns) {
      this.#said.say('Back where you were.');
    } else if ('moved' in news && asked && this.#isUnderWay) {
      this.#isUnderWay = false;
      const direction = asked.to < asked.from ? 'back' : 'later';
      const distance = duration(asked.from - asked.to);
      this.#said.say(`Fading to ${distance} ${direction}${WITH_SETTINGS[this.#choice]}.`);
    } else if ('offer' in news) {
      const hadOffer = this.#hasOffer;
      this.#hasOffer = Boolean(news.offer);
      if (hadOffer && !news.offer && !this.#returns) {
        this.#said.say('Caught up with where you were.');
      }
      if (!news.offer) this.#returns = false;
    }
  }
}
