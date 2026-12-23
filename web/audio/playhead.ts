import type { SampleTime, Update } from './messages';

/** Knows which moment of the timeline is heard, from what the player and the session report. */
export class Playhead {
  /** Moments of the timeline, each with the frame that plays it. Later ones have not been heard. */
  #moves: { frame: number; time: SampleTime }[] = [];
  #playedFrames = 0;
  /** Where the seek under way goes to. */
  #target: SampleTime | undefined;

  /** Frames of audio that were heard, or dropped because playback moved during a pause. */
  get playedFrames(): number {
    return this.#playedFrames;
  }

  /** The moment that is heard. */
  get position(): SampleTime {
    const heard = this.#moves.findLast(({ frame }) => frame <= this.#playedFrames);
    return heard ? heard.time + this.#playedFrames - heard.frame : 0;
  }

  /**
   * Where playback is going: to the target of a seek, to a move that is not heard yet, or nowhere
   * else than it is. Another step back counts from here.
   */
  get destination(): SampleTime {
    const last = this.#moves.at(-1);
    const isOnItsWay = last !== undefined && last.frame > this.#playedFrames;
    return this.#target ?? (isOnItsWay ? last.time : this.position);
  }

  /** Takes in how many frames the player has played. */
  advanceTo(playedFrames: number): void {
    this.#playedFrames = Math.max(this.#playedFrames, playedFrames);
  }

  /** Takes in what the session reports. */
  follow(update: Update): void {
    if (typeof update === 'string') return;
    if ('seek' in update) this.#target = update.seek?.target;
    if (!('moved' in update)) return;
    const { frame, time, dropped } = update.moved;
    if (dropped) this.#playedFrames = frame;
    const heard = this.#moves.findLastIndex((move) => move.frame <= this.#playedFrames);
    this.#moves = [...this.#moves.slice(Math.max(0, heard)), { frame, time }];
  }
}
