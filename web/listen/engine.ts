import type { ControlChange, SoundElement } from '../audio/messages.ts';
import type { Version } from './session.ts';
import { QUANTA_PER_SECOND, QUANTUM } from './time.ts';

/** The JavaScript module that `cargo xtask wasm` makes of some commit. */
export type EngineModule = typeof import('../audio/wasm/soundscape_wasm');

/** All that the tool needs of a build. */
type LiveSession = Pick<
  InstanceType<EngineModule['LiveSession']>,
  'execute' | 'render' | 'takeUpdates' | 'free'
>;

/** The least level at which an element still counts as playing, so that no note changes. */
const BARELY_ON = { low: 1, high: 1 };

/** One version, played from the start of its timeline. */
export class Rendition {
  readonly #session: LiveSession;
  readonly #version: Version;
  readonly #alone: SoundElement | undefined;
  /** The quantum that is rendered next. */
  #next = 0;
  #stepsDone = 0;

  /** With `alone`, all other elements are as good as silent, and play the same notes. */
  constructor(engine: EngineModule, version: Version, alone?: SoundElement) {
    this.#version = version;
    this.#alone = alone;
    const settings = sceneSettings(engine, version.scene).map((setting) => this.#allow(setting));
    this.#session = new engine.LiveSession(version.seed, settings, false, version.scene);
  }

  /** The quantum that is rendered next, from the start of the timeline. */
  get next(): number {
    return this.#next;
  }

  /** Fills this with the next quantum: the left channel, then the right. */
  render(quantum: Float32Array): void {
    const { steps } = this.#version;
    for (let step; (step = steps[this.#stepsDone]) && step.at <= this.#next; this.#stepsDone++) {
      const { command } = step;
      const isSetting = typeof command === 'object' && 'setControl' in command;
      this.#session.execute(isSetting ? { setControl: this.#allow(command.setControl) } : command);
    }
    this.#session.render(quantum);
    this.#next++;
    // Nobody reads them, but they would pile up.
    if (this.#next % QUANTA_PER_SECOND === 0) this.#session.takeUpdates();
  }

  free(): void {
    this.#session.free();
  }

  #allow(setting: ControlChange): ControlChange {
    if (!this.#alone || !('level' in setting)) return setting;
    const { element, range } = setting.level;
    if (element === this.#alone || range.high === 0) return setting;
    return { level: { element, range: BARELY_ON } };
  }
}

/** The values that a scene gives the controls, asked of the build itself, because builds differ. */
function sceneSettings(engine: EngineModule, scene: string): ControlChange[] {
  const session = new engine.LiveSession(1, [], false);
  try {
    session.execute({ changeScene: { name: scene } });
    session.render(new Float32Array(2 * QUANTUM));
    // First all controls of the default scene, then what is different in this one.
    const settings = session.takeUpdates().flatMap((update) => {
      return typeof update === 'object' && 'controls' in update ? update.controls : [];
    });
    if (settings.length === 0) throw new Error('the build does not tell what is set in a scene');
    return settings;
  } finally {
    session.free();
  }
}

/**
 * Throws the reason why a build cannot play a version: the tool uses something that it does not
 * have, or it refuses the scene or one of the changes.
 */
export function rehearse(engine: EngineModule, version: Version): void {
  const missing = missingParts(engine);
  if (missing.length > 0) {
    throw new Error(`the interface of this build is different: it has no ${missing.join(', ')}`);
  }
  // Right at the start, because playing up to the last change could take minutes. The buttons only
  // work once the music has begun.
  const steps = version.steps.map((step) => ({ ...step, at: Math.min(step.at, 1) }));
  const rendition = new Rendition(engine, { ...version, steps });
  const quantum = new Float32Array(2 * QUANTUM).fill(NaN);
  rendition.render(quantum);
  rendition.render(quantum);
  rendition.free();
  if (!quantum.every(Number.isFinite)) throw new Error('this build does not fill a chunk of audio');
}

function missingParts(engine: Partial<EngineModule>): string[] {
  if (typeof engine.LiveSession !== 'function') return ['LiveSession'];
  const session = engine.LiveSession.prototype as Partial<LiveSession>;
  const parts = ['execute', 'render', 'takeUpdates', 'free'] satisfies (keyof LiveSession)[];
  return parts
    .filter((part) => typeof session[part] !== 'function')
    .map((part) => `LiveSession.${part}`);
}
