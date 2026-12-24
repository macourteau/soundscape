/** Milliseconds that a context has to run again after it was asked to. */
const PATIENCE = 1000;

/** What the keeper needs of an `AudioContext`. */
type Context = Pick<AudioContext, 'state' | 'resume'> & EventTarget;

/**
 * Starts an audio context, and keeps it running for as long as sound is wanted.
 *
 * Browsers stop a context by themselves when the device fails or something else needs it. Some of
 * these stops end by themselves, others when the page asks for it.
 */
export class ContextKeeper {
  readonly #context: Context;
  readonly #onStopped: () => void;
  #isWanted = false;
  #isStarting = false;
  /** Runs from a stop until it is clear whether the context came back. */
  #patience: ReturnType<typeof setTimeout> | undefined;

  /** `onStopped` hears of a stop that lasts. Sound is no longer wanted then. */
  constructor(context: Context, onStopped: () => void) {
    this.#context = context;
    this.#onStopped = onStopped;
    context.addEventListener('statechange', () => {
      console.debug('Audio context:', context.state);
      // The end of the last pause can arrive after the start that follows it.
      if (this.#isStarting && context.state === 'suspended') return;
      this.#check();
    });
    context.addEventListener('error', () => {
      console.warn('The audio device failed. Audio context:', context.state);
      this.#check();
    });
  }

  /** Whether sound is wanted. */
  get isWanted(): boolean {
    return this.#isWanted;
  }

  /**
   * Resolves once the context runs or the browser refuses to start it. Call it directly in a click
   * or key handler.
   */
  async start(): Promise<void> {
    this.#isWanted = true;
    this.#isStarting = true;
    const started = this.#resume();
    // The state does not change if an interruption goes on, and then there is no event.
    if (this.#context.state === 'interrupted') this.#check();
    await started;
    this.#isStarting = false;
    this.#check();
  }

  /** Lets the context stop. */
  end(): void {
    this.#isWanted = false;
    clearTimeout(this.#patience);
    this.#patience = undefined;
  }

  /** Asks a context that has stopped to run again, once, and gives up if that does not help. */
  #check(): void {
    if (!this.#isWanted || this.#context.state === 'running' || this.#patience) return;
    this.#patience = setTimeout(() => {
      this.#patience = undefined;
      if (this.#context.state === 'running') return;
      console.warn('The sound has stopped. Audio context:', this.#context.state);
      this.end();
      this.#onStopped();
    }, PATIENCE);
    void this.#resume();
  }

  async #resume(): Promise<void> {
    try {
      await this.#context.resume();
    } catch (error) {
      console.warn('The audio context does not start', error);
    }
  }
}
