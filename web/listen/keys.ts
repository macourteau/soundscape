import type { Verdict } from './answers.ts';

/** What a key does. */
export type Action =
  | { type: 'toggle' }
  | { type: 'choose'; index: number }
  | { type: 'step'; by: 1 | -1 }
  | { type: 'block'; by: 1 | -1 }
  | { type: 'jump'; seconds: number }
  | { type: 'start' }
  | { type: 'loop' }
  | { type: 'view' }
  | { type: 'mono' }
  | { type: 'verdict'; verdict: Verdict | undefined }
  | { type: 'prefer' }
  | { type: 'remark' };

/** Seconds of a jump. */
export const JUMP_SECONDS = 5;

interface Shortcut {
  /** As the page lists them. */
  keys: string[];
  does: string;
  /** What each of the keys above stands for, by the name that the browser gives it. */
  actions: Record<string, Action>;
  /** Whether holding the key down does it again and again. */
  repeats?: boolean;
}

const choices = Object.fromEntries(
  Array.from('abcdefgh', (letter, index): [string, Action][] => [
    [letter, { type: 'choose', index }],
    [String(index + 1), { type: 'choose', index }],
  ]).flat(),
);

/** All shortcuts, in the order in which the page lists them. */
export const SHORTCUTS: Shortcut[] = [
  { keys: ['Space'], does: 'Play or pause', actions: { ' ': { type: 'toggle' } } },
  {
    keys: ['←', '→'],
    does: 'Previous or next version',
    actions: { ArrowLeft: { type: 'step', by: -1 }, ArrowRight: { type: 'step', by: 1 } },
  },
  { keys: ['A to H', '1 to 8'], does: 'This version', actions: choices },
  {
    keys: ['↑', '↓'],
    does: 'Previous or next block',
    actions: { ArrowUp: { type: 'block', by: -1 }, ArrowDown: { type: 'block', by: 1 } },
  },
  {
    keys: ['J', 'L'],
    does: `Back or forward ${JUMP_SECONDS} seconds`,
    actions: {
      j: { type: 'jump', seconds: -JUMP_SECONDS },
      l: { type: 'jump', seconds: JUMP_SECONDS },
    },
    repeats: true,
  },
  {
    keys: ['Home', 'S'],
    does: 'Start of the block',
    actions: { Home: { type: 'start' }, s: { type: 'start' } },
  },
  {
    keys: ['R'],
    does: 'Repeat the next 10 seconds, or stop repeating',
    actions: { r: { type: 'loop' } },
  },
  { keys: ['M'], does: 'Alone or in the mix', actions: { m: { type: 'view' } } },
  { keys: ['O'], does: 'Mono or stereo', actions: { o: { type: 'mono' } } },
  {
    keys: ['Y', 'U', 'N'],
    does: 'Yes, unsure or no to the version you hear',
    actions: {
      y: { type: 'verdict', verdict: 'yes' },
      u: { type: 'verdict', verdict: 'unsure' },
      n: { type: 'verdict', verdict: 'no' },
    },
  },
  {
    keys: ['Backspace'],
    does: 'Take that verdict back',
    actions: { Backspace: { type: 'verdict', verdict: undefined } },
  },
  { keys: ['P'], does: 'Prefer the version you hear', actions: { p: { type: 'prefer' } } },
  {
    keys: ['T'],
    does: 'Type a remark on it. Esc or Enter ends typing',
    actions: { t: { type: 'remark' } },
  },
];

/** What the page needs to know of a key that is pressed. */
export type KeyPress = Pick<
  KeyboardEvent,
  'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'repeat' | 'isComposing'
>;

/** What to do about a key, or nothing. `typing` says that it goes into a text. */
export function actionFor(press: KeyPress, typing: boolean): Action | undefined {
  if (typing || press.isComposing || press.metaKey || press.ctrlKey || press.altKey)
    return undefined;
  const key = press.key.length === 1 ? press.key.toLowerCase() : press.key;
  for (const { actions, repeats = false } of SHORTCUTS) {
    const action = Object.hasOwn(actions, key) ? actions[key] : undefined;
    if (action) return press.repeat && !repeats ? undefined : action;
  }
  return undefined;
}
