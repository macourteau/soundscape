import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { stubBrowser } from '../testing/fakes';
import { OwnScenes } from './own-scenes';

let stored: Map<string, string>;

beforeEach(() => {
  stored = stubBrowser();
});

afterEach(() => {
  vi.unstubAllGlobals();
});

test('saved scenes are there on the next visit, until they are removed', () => {
  expect(new OwnScenes().save({ name: 'Rain', controls: [{ echo: 1 }] })).toBe(true);
  const next = new OwnScenes();
  expect(next.list.value).toEqual([{ name: 'Rain', controls: [{ echo: 1 }] }]);

  next.remove(new Set(['Rain']));
  expect(new OwnScenes().list.value).toEqual([]);
});

test('names are taken in any case of letters, also those of the engine', () => {
  const scenes = new OwnScenes();
  scenes.save({ name: 'My scene 1', controls: [] });

  expect(scenes.has('everyday')).toBe(true);
  expect(scenes.has('MY SCENE 1')).toBe(true);
  expect(scenes.has('Rain')).toBe(false);
  expect(scenes.suggestion()).toBe('My scene 2');
});

test('unusable stored scenes are ignored', () => {
  stored.set('soundscape.scenes', '[{"name":1},null]');
  expect(new OwnScenes().list.value).toEqual([]);
});

test('a scene that cannot be stored still works, and the caller is told', () => {
  vi.spyOn(console, 'warn').mockImplementation(() => undefined);
  vi.stubGlobal('localStorage', {
    getItem: () => null,
    setItem: () => {
      throw new Error('full');
    },
  });
  const scenes = new OwnScenes();

  expect(scenes.save({ name: 'Rain', controls: [] })).toBe(false);
  expect(scenes.has('Rain')).toBe(true);
});
