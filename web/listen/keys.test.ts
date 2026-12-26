import { expect, test } from 'vitest';

import { actionFor, KEY_GROUPS, type KeyPress } from './keys.ts';

const SHORTCUTS = KEY_GROUPS.flatMap(({ shortcuts }) => shortcuts);

const press = (key: string, changes: Partial<KeyPress> = {}): KeyPress => {
  return {
    key,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    repeat: false,
    isComposing: false,
    ...changes,
  };
};

test('no key means two things', () => {
  const keys = SHORTCUTS.flatMap(({ actions }) => Object.keys(actions));
  expect(new Set(keys).size).toBe(keys.length);
});

test('letters work with caps lock on', () => {
  expect(actionFor(press('S'), false)).toEqual({ type: 'view' });
  expect(actionFor(press('Y'), false)).toEqual({ type: 'verdict', verdict: 'yes' });
});

test('nothing happens while typing or with the keys of the browser', () => {
  for (const { actions } of SHORTCUTS) {
    for (const key of Object.keys(actions)) {
      expect(actionFor(press(key), true)).toBeUndefined();
      expect(actionFor(press(key, { metaKey: true }), false)).toBeUndefined();
      expect(actionFor(press(key, { ctrlKey: true }), false)).toBeUndefined();
    }
  }
  expect(actionFor(press('toString'), false)).toBeUndefined();
});

test('holding a key down jumps on, and does not switch back and forth', () => {
  expect(actionFor(press('l', { repeat: true }), false)).toEqual({ type: 'jump', seconds: 5 });
  expect(actionFor(press('s', { repeat: true }), false)).toBeUndefined();
});
