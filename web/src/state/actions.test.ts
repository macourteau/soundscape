import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { Extras } from '../session/sound';
import { at, FakeSound, noteOff, noteOn, stubBrowser } from '../testing/fakes';
import { Adjusting } from './adjusting';
import { Keeping } from './keeping';
import { NoticePlace } from './notices';
import { Seeking } from './seeking';
import { SoundModel } from './sound-model';

let sound: FakeSound;
let model: SoundModel;
let said: NoticePlace;
let extras: { [Name in keyof Extras]: ReturnType<typeof vi.fn<Extras[Name]>> };

beforeEach(() => {
  vi.useFakeTimers();
  stubBrowser();
  const done = () => vi.fn(() => Promise.resolve());
  extras = {
    ...{ changeScene: done(), cancelSceneChange: done(), stayLikeThis: done(), moveOn: done() },
    ...{ startRecording: done(), stopRecording: done(), downloadRecording: done() },
    ...{ discardRecording: done(), saveStretch: vi.fn(() => Promise.resolve('a.wav')) },
  };
  sound = new FakeSound();
  sound.extras = extras;
  model = new SoundModel(sound.start);
  said = new NoticePlace();
  sound.begin(1000);
  model.toggle();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Plays on for some seconds. */
function play(seconds: number): void {
  sound.playedFrames += at(seconds);
  model.catchUp();
}

async function settle(): Promise<void> {
  await vi.advanceTimersByTimeAsync(0);
}

function text(): string | undefined {
  return said.current.value?.text;
}

function press(label: string): void {
  const action = said.current.value?.actions.find((action) => action?.label.startsWith(label));
  if (!action) throw new Error(`nothing offers ${label}`);
  action.run();
}

describe('seeking', () => {
  let seeking: Seeking;

  beforeEach(() => {
    seeking = new Seeking(model, said);
  });

  test('back goes to an earlier moment, and further back from a target', () => {
    seeking.back(300);
    expect(sound.sent).toEqual([{ seek: { to: at(700), hidden: false } }]);

    sound.tell({ seek: { target: at(700), asking: true, percent: 0 } });
    seeking.back(300);
    expect(sound.sent.at(-1)).toEqual({ seek: { to: at(400), hidden: false } });
  });

  test('a seek stays within what can be reached', () => {
    sound.tell({ reach: { earliest: at(900), saved: false } });
    play(1);
    seeking.back(300);
    expect(sound.sent.at(-1)).toMatchObject({ seek: { to: at(900) } });

    expect(seeking.reachable(5000)).toBe(1001);
    sound.tell({ offer: { origin: at(1500), choices: false } });
    play(1);
    expect(seeking.reachable(5000)).toBe(1500);
  });

  test('a seek to where playback is does nothing', () => {
    seeking.to(999);
    expect(sound.sent).toEqual([]);
  });

  test('a hidden tab says so', () => {
    vi.stubGlobal('document', { hidden: true });
    seeking.back(30);
    expect(sound.sent).toMatchObject([{ seek: { hidden: true } }]);
  });

  test('the message comes when the move is heard, with the choice', () => {
    seeking.back(300);
    seeking.choose('keepCurrent');
    expect(text()).toBeUndefined();

    sound.tell({ moved: { frame: at(1), time: at(700), dropped: false } });
    expect(text()).toBeUndefined();
    play(1);
    expect(text()).toBe('Fading to 5 min back, with your current settings.');
  });

  test('a cancelled seek says nothing when playback moves for another reason', () => {
    seeking.back(300);
    seeking.cancel();
    sound.tell({ moved: { frame: at(1), time: at(700), dropped: false } });
    play(1);

    expect(sound.sent.at(-1)).toBe('cancelSeek');
    expect(text()).toBeUndefined();
  });

  test('returning and catching up end in different words', () => {
    sound.tell({ offer: { origin: at(1200), choices: true } });
    play(1);
    seeking.goHome();
    sound.tell({ moved: { frame: at(2), time: at(1200), dropped: false } }, { offer: null });
    play(2);
    expect(text()).toBe('Back where you were.');

    sound.tell({ offer: { origin: at(1300), choices: false } });
    play(1);
    sound.tell({ offer: null });
    play(1);
    expect(text()).toBe('Caught up with where you were.');
  });

  test('a refused command gives its reason', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    sound.refusal = 'there is no choice to make';
    seeking.chooseLate('keepCurrent');
    await settle();

    expect(text()).toBe('That did not work: there is no choice to make.');
  });
});

describe('less of that', () => {
  let adjusting: Adjusting;
  const levelOf = (element: 'bells' | 'pads') => model.session.value.controls?.level[element];

  beforeEach(() => {
    adjusting = new Adjusting(model, said);
    sound.tell(
      { event: noteOn(1000, 1) },
      { event: noteOff(1001, 1) },
      // The bells are loud, then the tuned noise, then the pads.
      { levels: { time: at(1000), levels: [0, 300, 0, 200, 0, 700, 0, 0] } },
    );
    play(1);
  });

  test('turns down what was noticed last, and undo restores it', () => {
    adjusting.less();
    expect(levelOf('bells')).toEqual({ low: 248, high: 385 });
    expect(text()).toBe('Turned the bells down.');

    press('Undo');
    expect(levelOf('bells')).toEqual({ low: 450, high: 700 });
    expect(text()).toBe('The bells are back as before.');
  });

  test('offers the next sound instead', () => {
    adjusting.less();
    press('No, the tuned noise');

    expect(levelOf('bells')).toEqual({ low: 450, high: 700 });
    expect(model.session.value.controls?.level.tunedNoise).toEqual({ low: 110, high: 248 });
  });

  test('does nothing in silence', () => {
    sound.tell({ levels: { time: at(1001), levels: [0, 0, 0, 0, 0, 0, 0, 0] } });
    play(1);
    adjusting.less();

    expect(sound.sent).toEqual([]);
    expect(text()).toBe('Nothing is loud enough to turn down.');
  });
});

describe('a scene change', () => {
  test('can be cancelled for a while', () => {
    sound.tell({ scene: { name: 'Everyday', changing: false } });
    play(1);
    const adjusting = new Adjusting(model, said);
    adjusting.changeScene({ name: 'Still' });
    expect(extras.changeScene).toHaveBeenCalledWith({ name: 'Still' });
    expect(adjusting.isChangingScene).toBe(true);

    press('Cancel');
    expect(extras.cancelSceneChange).toHaveBeenCalledOnce();
    expect(adjusting.isChangingScene).toBe(false);
    expect(text()).toBe('Staying with Everyday.');

    adjusting.changeScene({ name: 'Still' });
    vi.advanceTimersByTime(60_000);
    expect(adjusting.isChangingScene).toBe(false);
  });
});

describe('recording', () => {
  test('goes on over a seek and holds both parts', async () => {
    const keeping = new Keeping(model, said);
    keeping.toggleRecording();
    await settle();
    play(10);
    sound.tell({ moved: { frame: sound.playedFrames + at(1), time: at(500), dropped: false } });
    play(5);

    expect(keeping.recorded).toBe(15);
    expect(keeping.parts).toEqual([
      { from: 1000, to: 1011 },
      { from: 500, to: 504 },
    ]);
  });

  test('stops growing, and waits to be downloaded or discarded', async () => {
    const keeping = new Keeping(model, said);
    keeping.toggleRecording();
    await settle();
    play(10);
    keeping.toggleRecording();
    await settle();
    play(10);

    expect(keeping.parts).toEqual([{ from: 1000, to: 1010 }]);
    expect(said.current.value).toMatchObject({ text: 'Recorded 10 s.', stays: true });
    press('Discard');
    expect(extras.discardRecording).toHaveBeenCalledOnce();
    expect(keeping.parts).toEqual([]);
  });

  test('starts playback', () => {
    model.toggle();
    new Keeping(model, said).toggleRecording();
    expect(model.playing.value).toBe(true);
  });
});

describe('saving a stretch', () => {
  test('offers the last five minutes and says when the file is there', async () => {
    const keeping = new Keeping(model, said);
    keeping.selectRecent();
    keeping.manner.set('finishedPiece');
    keeping.save('midi');
    expect(said.current.value).toMatchObject({ text: 'Exporting 5 min as MIDI.', stays: true });
    expect(keeping.stretch.value).toBeUndefined();

    await settle();
    const stretch = { from: at(700), to: at(1000) };
    expect(extras.saveStretch).toHaveBeenCalledWith(stretch, 'midi', 'finishedPiece');
    expect(text()).toBe('Saved a.wav, 5 min.');
  });

  test('as heard, unless the listener says otherwise', () => {
    expect(new Keeping(model, said).manner.value).toBe('asHeard');
  });

  test('says why it failed', async () => {
    extras.saveStretch.mockRejectedValue(new Error('the disk is full'));
    const keeping = new Keeping(model, said);
    keeping.selectRecent();
    keeping.save('audio');
    await settle();

    expect(text()).toBe('The disk is full.');
  });
});
