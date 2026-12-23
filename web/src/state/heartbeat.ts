/** Milliseconds between two steps while the page is in use, and when it is left alone. */
const IN_USE = 250;
const LEFT_ALONE = 1000;

/** The page counts as left alone after this many milliseconds without input. */
const PATIENCE = 60_000;

/**
 * Runs what follows playback on the page: a few small steps a second, fewer when nobody interacts
 * or motion is unwanted, and none while playback is paused or the tab is hidden.
 */
export class Heartbeat {
  readonly #steps = new Set<() => void>();
  readonly #isPlaying: () => boolean;
  readonly #calm = matchMedia('(prefers-reduced-motion: reduce)');
  #timer: ReturnType<typeof setTimeout> | undefined;
  #lastInput = performance.now();

  constructor(isPlaying: () => boolean) {
    this.#isPlaying = isPlaying;
    for (const type of ['pointerdown', 'pointermove', 'keydown', 'wheel'] as const) {
      const onInput = () => {
        const wasLeft = performance.now() - this.#lastInput > PATIENCE;
        this.#lastInput = performance.now();
        if (wasLeft) this.beat();
      };
      window.addEventListener(type, onInput, { capture: true, passive: true });
    }
    document.addEventListener('visibilitychange', () => {
      this.beat();
    });
  }

  /** Adds a step. Returns a function that removes it. */
  onBeat(step: () => void): () => void {
    this.#steps.add(step);
    return () => this.#steps.delete(step);
  }

  /** Runs every step now, and then regularly for as long as there is something to follow. */
  beat(): void {
    clearTimeout(this.#timer);
    if (document.hidden) return;
    for (const step of this.#steps) step();
    if (!this.#isPlaying()) return;
    const isUsed = performance.now() - this.#lastInput < PATIENCE && !this.#calm.matches;
    this.#timer = setTimeout(
      () => {
        this.beat();
      },
      isUsed ? IN_USE : LEFT_ALONE,
    );
  }
}
