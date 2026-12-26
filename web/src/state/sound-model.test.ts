import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { at, CONTROLS, FakeSound, harmony, LEAD, logged, stubBrowser } from '../testing/fakes';
import { SoundModel } from './sound-model';

let sound: FakeSound;
let model: SoundModel;
let stored: Map<string, string>;

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(console, 'warn').mockImplementation(() => undefined);
  stored = stubBrowser();
  sound = new FakeSound();
  model = new SoundModel(sound.start);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** Lets answers from the session arrive. */
async function answers(): Promise<void> {
  await vi.advanceTimersByTimeAsync(0);
}

test('what the session tells shows when it is heard', () => {
  sound.begin();
  model.toggle();
  sound.tell({ change: logged(0.2, { echo: 1 }) });
  expect(model.session.value.timeline.changes).toEqual([]);

  sound.playedFrames = LEAD;
  model.catchUp();
  expect(model.session.value.timeline.changes).toHaveLength(1);
});

test('the position follows playback, also after a move', () => {
  sound.begin(100);
  expect(model.position).toBe(100);
  model.toggle();
  sound.tell({ moved: { frame: at(2), time: at(40), dropped: false } });

  sound.playedFrames = at(1.5);
  model.catchUp();
  expect(model.position).toBe(101.5);
  sound.playedFrames = at(2.5);
  model.catchUp();
  expect(model.position).toBe(40.5);
});

test('a saved timeline counts as begun, an empty one does not', () => {
  sound.begin(0);
  expect(model.hasBegun.value).toBe(false);

  sound.begin(100);
  expect(model.hasBegun.value).toBe(true);
});

describe('a control', () => {
  test('keeps its value until the change is heard', async () => {
    sound.begin();
    model.toggle();
    model.setControl({ echo: 10 });
    expect(model.session.value.controls?.echo).toBe(10);
    expect(sound.sent).toEqual([{ setControl: { echo: 10 } }]);

    await answers();
    expect(model.session.value.controls?.echo).toBe(10);
    sound.tell({ controls: [{ echo: 10 }] });
    sound.playedFrames = 2 * LEAD;
    model.catchUp();
    expect(model.session.value.controls?.echo).toBe(10);
  });

  test('goes back if the session refuses', async () => {
    sound.begin();
    sound.refusal = 'no';
    model.setControl({ echo: 10 });

    await answers();
    expect(model.session.value.controls).toEqual(CONTROLS);
  });
});

test('a seek is not overtaken by a change made before it', () => {
  sound.begin();
  model.setControl({ echo: 10 });
  model.setControl({ echo: 20 });
  void model.send({ seek: { to: 0, hidden: false } });

  expect(sound.sent).toEqual([
    { setControl: { echo: 10 } },
    { setControl: { echo: 20 } },
    { seek: { to: 0, hidden: false } },
  ]);
});

test('the question of a seek does not wait for the sound', () => {
  sound.begin(100);
  model.toggle();
  sound.tell({ seek: { target: 0, asking: true, percent: 0 } });

  expect(model.session.value.seek?.asking).toBe(true);
});

test('a picked key is on its way at once, and the harmony ends that', () => {
  sound.begin();
  sound.tell({ event: harmony(0) });
  model.toggle();
  model.setControl({ key: 7 });
  expect(model.moment.value).toMatchObject({ key: 2, keyIsComing: true });

  sound.playedFrames = at(1);
  model.catchUp();
  sound.tell({ event: harmony(1, { key: 7 }) });
  sound.playedFrames = at(2);
  model.catchUp();
  expect(model.moment.value).toMatchObject({ key: 7, keyIsComing: false });
});

test('pressing play and pause', () => {
  model.toggle();
  expect([model.playing.value, model.hasBegun.value]).toEqual([true, true]);
  expect(sound.play).toHaveBeenCalledOnce();

  model.toggle();
  expect(model.playing.value).toBe(false);
  expect(sound.pause).toHaveBeenCalledOnce();
});

test('sound that the device stopped waits for the listener to press play', () => {
  model.toggle();
  sound.listener?.onStopped();
  expect([model.playing.value, model.isStopped.value]).toEqual([false, true]);

  model.toggle();
  expect([model.playing.value, model.isStopped.value]).toEqual([true, false]);
  expect(sound.play).toHaveBeenCalledTimes(2);
  expect(sound.pause).not.toHaveBeenCalled();
});

test('a failure stops playback and is remembered', () => {
  model.toggle();
  sound.listener?.onFailure({ reason: 'broken' });
  // What follows comes from it.
  sound.listener?.onFailure({ reason: 'broken as well' });

  expect([model.playing.value, model.failure.value]).toEqual([false, { reason: 'broken' }]);
});

test('another piece begins with the settings as they are, or as they were saved', async () => {
  await model.forget();
  expect(sound.forget).toHaveBeenLastCalledWith(undefined);

  sound.begin();
  sound.tell({ scene: { name: 'Still', changing: false } });
  model.toggle();
  sound.playedFrames = LEAD;
  model.catchUp();
  model.setControl({ tempo: 90_000 });
  await model.forget();
  const settings = sound.forget.mock.lastCall?.[0];
  expect(settings?.scene).toBe('Still');
  expect(settings?.controls).toContainEqual({ tempo: 90_000 });
});

describe('the volume', () => {
  test('is kept for the next visit', () => {
    model.setVolume(0.3);
    const next = new FakeSound();
    const again = new SoundModel(next.start);

    expect(again.volume.value).toBe(0.3);
    expect(next.setVolume.mock.lastCall).toEqual(sound.setVolume.mock.lastCall);
  });

  test('that was a plain gain for sound half as loud stays as loud', () => {
    stored.set('soundscape.volume', '0.5');
    const next = new FakeSound();
    const converted = new SoundModel(next.start);
    expect(next.setVolume.mock.lastCall?.[0]).toBeCloseTo(0.25);

    // It counts only until the listener moves the slider.
    converted.setVolume(0.9);
    expect(new SoundModel(new FakeSound().start).volume.value).toBe(0.9);
  });

  test('has a usual value if what is stored makes no sense', () => {
    for (const name of ['soundscape.volume', 'soundscape.volume-slider']) {
      for (const nonsense of ['7', '{']) {
        stored.set(name, nonsense);
        expect(new SoundModel(new FakeSound().start).volume.value).toBe(0.6);
      }
    }
  });
});
