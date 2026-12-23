import type { SoundElement } from '../../audio/messages';
import type { Extras, SceneChoice } from '../session/sound';
import { capital, ELEMENT_NAMES, elementIs } from '../words';
import type { NoticePlace } from './notices';
import { mostNoticeable } from './noticeable';
import type { SoundModel } from './sound-model';

/** What "Less of that" leaves of a level. */
const LESS = 0.55;

/** Milliseconds for which a scene change counts as going on. */
const SCENE_CHANGE = 25_000;

/** The buttons that change several things at once, or choose what to change. */
export class Adjusting {
  readonly #model: SoundModel;
  readonly #said: NoticePlace;
  /** Until when the last scene change can be cancelled, in milliseconds of the page's clock. */
  #changingUntil = 0;
  #sceneBefore: string | undefined;

  constructor(model: SoundModel, said: NoticePlace) {
    this.#model = model;
    this.#said = said;
  }

  /** Turns down the most noticeable recent sound. */
  less(): void {
    const { score, levels } = this.#model.drawn;
    this.#lessOf(mostNoticeable(score, levels, this.#model.position));
  }

  /** Glides to another scene. For a while it can be cancelled. */
  changeScene(scene: SceneChoice): void {
    this.#sceneBefore = this.#model.session.value.scene;
    this.#ask((extras) => extras.changeScene(scene));
    if (!this.#model.hasBegun.value) return;
    this.#changingUntil = performance.now() + SCENE_CHANGE;
    const cancel = () => {
      this.cancelSceneChange();
    };
    this.#said.say(`Crossfading to ${scene.name}.`, [{ label: 'Cancel', run: cancel }]);
  }

  get isChangingScene(): boolean {
    return performance.now() < this.#changingUntil;
  }

  cancelSceneChange(): void {
    this.#changingUntil = 0;
    this.#ask((extras) => extras.cancelSceneChange());
    const before = this.#sceneBefore ?? 'the sound as it was';
    this.#said.say(`Staying with ${before}.`);
  }

  stayLikeThis(): void {
    this.#ask((extras) => extras.stayLikeThis());
    this.#said.say('Holding near this harmony for 15 minutes, then easing back.');
  }

  moveOn(): void {
    this.#ask((extras) => extras.moveOn());
    this.#said.say('Moving to a different harmony and instruments.');
  }

  /** Turns down the first of these, and offers the second instead. */
  #lessOf([element, ...others]: SoundElement[]): void {
    const { controls } = this.#model.session.value;
    if (!element || !controls) {
      this.#said.say('Nothing is loud enough to turn down.');
      return;
    }
    const { low, high } = controls.level[element];
    const setLevel = (low: number, high: number) => {
      this.#model.setControl({ level: { element, range: { low, high } } });
    };
    setLevel(Math.round(low * LESS), Math.round(high * LESS));

    const next = others[0];
    const lessOfNext = () => {
      this.#lessOf(others);
    };
    const undo = () => {
      setLevel(low, high);
      this.#said.say(`The ${elementIs(element)} back as before.`, [
        undefined,
        next && { label: `Less ${ELEMENT_NAMES[next]} instead`, run: lessOfNext },
      ]);
    };
    const chooseNext = () => {
      setLevel(low, high);
      lessOfNext();
    };
    this.#said.say(`Turned the ${ELEMENT_NAMES[element]} down.`, [
      { label: 'Undo', run: undo },
      next && { label: `No, the ${ELEMENT_NAMES[next]}`, run: chooseNext },
    ]);
  }

  #ask(request: (extras: Extras) => Promise<void>): void {
    const { extras } = this.#model;
    if (!extras) return;
    request(extras).catch((error: unknown) => {
      this.#said.say(`${capital((error as Error).message)}.`);
    });
  }
}
