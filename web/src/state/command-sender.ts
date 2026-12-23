import type { ControlChange } from '../../audio/messages';
import { type ControlName, controlName } from './controls';

/** Milliseconds between two commands for one control. */
const INTERVAL = 100;

/**
 * Passes on control changes, but not every step of a slider that is being dragged: each one is
 * logged, saved and makes the session plan again.
 */
export class ControlSender {
  readonly #send: (command: number, change: ControlChange) => void;
  /** Controls that were sent within the interval, with what has to follow. */
  readonly #recent = new Map<ControlName, (() => void) | undefined>();

  constructor(send: (command: number, change: ControlChange) => void) {
    this.#send = send;
  }

  /** Sends a change now, or at the end of the interval unless another one replaces it. */
  change(command: number, change: ControlChange): void {
    const name = controlName(change);
    const send = () => {
      this.#send(command, change);
      this.#recent.set(name, undefined);
      setTimeout(() => {
        const next = this.#recent.get(name);
        this.#recent.delete(name);
        next?.();
      }, INTERVAL);
    };
    if (this.#recent.has(name)) this.#recent.set(name, send);
    else send();
  }

  /** Sends what is waiting at once, so that the next command comes after it. */
  flush(): void {
    for (const [name, next] of this.#recent) {
      this.#recent.set(name, undefined);
      next?.();
    }
  }
}
