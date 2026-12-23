import type { Update } from '../../audio/messages';
import type { News } from './session-state';

/** Playback runs this many frames ahead of the listener. */
const LEAD = 10 * 1024;

type Move = Extract<Update, { moved: unknown }>['moved'];

/**
 * Holds back what the session reports until it is heard, and knows which moment that is.
 *
 * The session does not say which frame an update belongs to, except where playback moves. All
 * others are taken to be heard after the usual delay, which is right to within a few milliseconds.
 */
export class Hearing {
  /** With the frame at which each is heard. */
  readonly #waiting: { frame: number; news: News }[] = [];
  #last: Move = { frame: 0, time: 0, dropped: false };

  /** Takes in news that arrived when this many frames had been played. */
  add(news: News, playedFrames: number): void {
    const usual = Math.max(this.#waiting.at(-1)?.frame ?? 0, playedFrames + LEAD);
    this.#waiting.push({ frame: moveIn(news)?.frame ?? usual, news });
  }

  /**
   * Hands over what has been heard by now, in order. While playback is paused nothing else will be
   * heard, so only a move of playback has to wait, unless it skips what was not heard.
   */
  take(playedFrames: number, playing: boolean): News[] {
    const next = this.#waiting.findIndex(({ frame, news }) => {
      const move = moveIn(news);
      return frame > playedFrames && (move ? !move.dropped : playing);
    });
    const heard = this.#waiting.splice(0, next < 0 ? this.#waiting.length : next);
    for (const { news } of heard) this.#last = moveIn(news) ?? this.#last;
    return heard.map(({ news }) => news);
  }

  /** The moment that is heard, in samples of the timeline. */
  position(playedFrames: number): number {
    return this.#last.time + Math.max(0, playedFrames - this.#last.frame);
  }
}

function moveIn(news: News): Move | undefined {
  return typeof news === 'object' && 'moved' in news ? news.moved : undefined;
}
