/** A value that moves to its target like a damped spring, so that it can turn round midway. */
export class Spring {
  value: number;
  #target: number;
  #speed = 0;
  readonly #stiffness: number;
  /** How close to the target counts as there. */
  readonly #precision: number;

  constructor(stiffness: number, value = 0, precision = 0.0015) {
    this.#stiffness = stiffness;
    this.#precision = precision;
    this.value = value;
    this.#target = value;
  }

  get target(): number {
    return this.#target;
  }

  get isResting(): boolean {
    return this.value === this.#target && this.#speed === 0;
  }

  aim(target: number): void {
    this.#target = target;
  }

  jump(target: number): void {
    this.#target = target;
    this.value = target;
    this.#speed = 0;
  }

  /** Moves on by some seconds. */
  step(seconds: number): void {
    const distance = this.value - this.#target;
    const pull = (this.#speed + this.#stiffness * distance) * seconds;
    const decay = Math.exp(-this.#stiffness * seconds);
    this.value = this.#target + (distance + pull) * decay;
    this.#speed = (this.#speed - this.#stiffness * pull) * decay;
    const isClose = Math.abs(this.value - this.#target) < this.#precision;
    if (isClose && Math.abs(this.#speed) < this.#precision * 20) this.jump(this.#target);
  }
}
