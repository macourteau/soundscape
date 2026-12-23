import type { ControlChange, Offer, Reach, SeekProgress, Update } from '../../audio/messages';
import type { ExtraUpdate, Temperature } from '../session/sound';
import { type ControlName, type Controls, controlName, controlsFrom, withChange } from './controls';
import { followTimeline, type KnownTimeline, NOTHING_YET } from './timeline';

/** Something that changes what the page shows. */
export type News =
  | Update
  | ExtraUpdate
  /** The session has dealt with the command of this number. */
  | { answered: number };

/** A control change that the session has not answered yet. */
interface Wish {
  /** The number of the command that carries it. */
  command: number;
  change: ControlChange;
}

/** Everything the session has told the page. */
export interface SessionState {
  /** The controls as the listener set them last. Unknown until the session has started. */
  controls: Controls | undefined;
  /** The controls that the session has confirmed. */
  confirmed: Controls | undefined;
  wishes: Partial<Record<ControlName, Wish>>;
  timeline: KnownTimeline;
  seek: SeekProgress | undefined;
  offer: Offer | undefined;
  reach: Reach | undefined;
  temperature: Temperature | undefined;
  scene: string | undefined;
}

export const SILENCE: SessionState = {
  controls: undefined,
  confirmed: undefined,
  wishes: {},
  timeline: NOTHING_YET,
  seek: undefined,
  offer: undefined,
  reach: undefined,
  temperature: undefined,
  scene: undefined,
};

/** The state after some news. */
export function follow(state: SessionState, news: News): SessionState {
  if (news === 'seekFailed') return { ...state, seek: undefined };
  if ('answered' in news) return withoutWish(state, news.answered);
  if ('controls' in news) {
    const confirmed = state.confirmed
      ? news.controls.reduce(withChange, state.confirmed)
      : controlsFrom(news.controls);
    return withWishes({ ...state, confirmed });
  }
  if ('seek' in news) return { ...state, seek: news.seek ?? undefined };
  if ('offer' in news) return { ...state, offer: news.offer ?? undefined };
  if ('temperature' in news) return { ...state, temperature: news.temperature };
  if ('scene' in news) return { ...state, scene: news.scene.name ?? undefined };
  const reach = 'reach' in news ? news.reach : state.reach;
  return { ...state, reach, timeline: followTimeline(state.timeline, news) };
}

/** The state after the listener changed a control, before the session has heard of it. */
export function wish(state: SessionState, command: number, change: ControlChange): SessionState {
  const wishes = { ...state.wishes, [controlName(change)]: { command, change } };
  return withWishes({ ...state, wishes });
}

/** Answers come in the order of the commands, so only a wish that nothing replaced ends here. */
function withoutWish(state: SessionState, command: number): SessionState {
  const others = Object.entries(state.wishes).filter(([, wish]) => wish.command !== command);
  return withWishes({ ...state, wishes: Object.fromEntries(others) });
}

function withWishes(state: SessionState): SessionState {
  if (!state.confirmed) return state;
  const changes = Object.values(state.wishes).map(({ change }) => change);
  return { ...state, controls: changes.reduce(withChange, state.confirmed) };
}
