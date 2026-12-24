import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { at, FakeSound, noteOff, noteOn, stubBrowser } from '../testing/fakes';
import { Adjusting } from './adjusting';
import { Keeping } from './keeping';
import { NoticePlace } from './notices';
import { Seeking } from './seeking';
import { SoundModel } from './sound-model';

let sound: FakeSound;
let model: SoundModel;
let said: NoticePlace;

beforeEach(() => {
  vi.useFakeTimers();
  stubBrowser();
  sound = new FakeSound();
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
  test('can be cancelled until it has arrived', () => {
    sound.tell({ scene: { name: 'Everyday', changing: false } });
    play(1);
    const adjusting = new Adjusting(model, said);
    adjusting.changeScene({ name: 'Still' });
    sound.tell({ scene: { name: 'Still', changing: true } });
    play(1);
    expect(adjusting.isChangingScene).toBe(true);

    press('Cancel');
    expect(sound.sent).toEqual([{ changeScene: { name: 'Still' } }, 'cancelSceneChange']);
    expect(text()).toBe('Staying with Everyday.');

    sound.tell({ scene: { name: 'Everyday', changing: false } });
    play(1);
    expect(adjusting.isChangingScene).toBe(false);
  });

  test('that is refused says why', async () => {
    const adjusting = new Adjusting(model, said);
    sound.refusal = 'there is no scene of this name';
    adjusting.changeScene({ name: 'Still' });
    await settle();
    expect(text()).toBe('There is no scene of this name.');
  });
});

describe('recording', () => {
  let keeping: Keeping;

  beforeEach(() => {
    keeping = new Keeping(model, said);
  });

  /** Records for some seconds. */
  async function record(seconds: number): Promise<void> {
    keeping.toggleRecording();
    await settle();
    play(seconds);
    keeping.toggleRecording();
    await settle();
  }

  test('goes on over a seek and holds both parts', async () => {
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
    await record(10);
    play(10);

    expect(keeping.parts).toEqual([{ from: 1000, to: 1010 }]);
    expect(said.current.value).toMatchObject({ text: 'Recorded 10 s.', stays: true });
    press('Discard');
    expect(sound.files.discardRecording).toHaveBeenCalledOnce();
    expect(keeping.parts).toEqual([]);
  });

  test('would be lost with the page until it is discarded', async () => {
    expect(keeping.isUnsaved).toBe(false);
    keeping.toggleRecording();
    expect(keeping.isUnsaved).toBe(true);
    await settle();
    play(10);
    expect(keeping.isUnsaved).toBe(true);
    keeping.toggleRecording();
    expect(keeping.isUnsaved).toBe(true);
    await settle();
    // Nobody tells the page whether a download arrives.
    press('Download');
    await settle();
    expect(keeping.isUnsaved).toBe(true);
    press('Discard');
    await settle();
    expect(keeping.isUnsaved).toBe(false);
  });

  test('starts playback', () => {
    model.toggle();
    keeping.toggleRecording();
    expect(model.playing.value).toBe(true);
  });

  test('the offer comes back after another message, also once it was downloaded', async () => {
    await record(10);
    said.say('Saved a.wav, 5 min.');
    said.clear();
    expect(said.current.value).toMatchObject({ text: 'Recorded 10 s.', isOver: false });

    for (const times of [1, 2]) {
      press('Download');
      await settle();
      expect(sound.files.downloadRecording).toHaveBeenCalledTimes(times);
      expect(said.current.value).toMatchObject({ text: 'Did the file arrive?', stays: true });
      said.say('Saved a.wav, 5 min.');
      said.clear();
      expect(said.current.value).toMatchObject({ text: 'Did the file arrive?', isOver: false });
    }
    press('Discard');
    said.clear();
    expect(said.current.value).toMatchObject({ text: 'Recording discarded.', isOver: true });
  });

  test('a new one never replaces one that was not discarded', async () => {
    await record(10);
    for (const answer of ['Download', 'Discard']) {
      keeping.toggleRecording();
      await settle();
      expect(sound.files.startRecording).toHaveBeenCalledOnce();
      expect(text()).toBe('Keep the last one?');
      press(answer);
      await settle();
    }
    keeping.toggleRecording();
    expect(sound.files.startRecording).toHaveBeenCalledTimes(2);
  });

  test('says when its end is missing, and offers the rest', async () => {
    keeping.toggleRecording();
    await settle();
    play(10);
    const reason = 'the end of the recording is missing: the disk is full';
    sound.files.stopRecording.mockImplementation(() => {
      sound.files.startRecording.mock.lastCall?.[0](reason);
      return Promise.resolve();
    });
    keeping.toggleRecording();
    await settle();

    expect(text()).toBe('The end of the recording is missing: the disk is full.');
    said.clear();
    expect(text()).toBe('Ended at 10 s.');
  });

  test('can still be discarded if its files are not handed over', async () => {
    sound.files.stopRecording.mockRejectedValue(new Error('the disk is gone'));
    await record(10);
    expect(text()).toBe('The disk is gone.');
    said.clear();
    press('Discard');
    keeping.toggleRecording();
    expect(sound.files.startRecording).toHaveBeenCalledTimes(2);
  });

  test('pressing the button twice starts it once', async () => {
    keeping.toggleRecording();
    keeping.toggleRecording();
    await settle();
    expect(sound.files.startRecording).toHaveBeenCalledOnce();
    expect(keeping.recording.value?.isRunning).toBe(true);
  });

  test('one that had to end says why, and what there is can be downloaded', async () => {
    keeping.toggleRecording();
    await settle();
    play(10);
    sound.files.startRecording.mock.lastCall?.[0]('the browser has no more room for files');
    play(10);

    expect(text()).toBe('The browser has no more room for files.');
    expect(keeping.recording.value?.isRunning).toBe(false);
    said.clear();
    expect(text()).toBe('Ended at 10 s.');
    press('Download');
    expect(sound.files.downloadRecording).toHaveBeenCalledOnce();
  });

  test('one that cannot start says why', async () => {
    sound.files.startRecording.mockRejectedValue(new Error('there is no room'));
    keeping.toggleRecording();
    await settle();
    expect(text()).toBe('There is no room.');
    expect(keeping.recording.value).toBeUndefined();
  });
});

describe('saving a stretch', () => {
  let keeping: Keeping;

  beforeEach(() => {
    keeping = new Keeping(model, said);
    keeping.selectRecent();
  });

  test('offers the last five minutes and says when the file is there', async () => {
    keeping.manner.set('finishedPiece');
    keeping.save('midi');
    expect(said.current.value).toMatchObject({ text: 'Exporting 5 min as MIDI.', stays: true });
    expect(keeping.stretch.value).toBeUndefined();

    await settle();
    const stretch = { from: at(700), to: at(1000), format: 'midi', manner: 'finishedPiece' };
    expect(sound.files.saveStretch.mock.lastCall?.[0]).toEqual(stretch);
    expect(text()).toBe('Saved a.wav, 5 min.');
  });

  test('as heard, unless the listener says otherwise', () => {
    expect(keeping.manner.value).toBe('asHeard');
  });

  test('shows how far it is, and offers no other stretch meanwhile', async () => {
    let finish: (name: string | undefined) => void = () => undefined;
    sound.files.saveStretch.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    keeping.save('audio');
    expect(keeping.saving.value).toBe(0);
    sound.files.saveStretch.mock.lastCall?.[1](34);
    expect(keeping.saving.value).toBe(34);
    keeping.selectRecent();
    expect(keeping.stretch.value).toBeUndefined();

    keeping.cancelSaving();
    expect(sound.files.cancelSaving).toHaveBeenCalledOnce();
    finish(undefined);
    await settle();
    expect(text()).toBe('Nothing was saved.');
    expect(keeping.saving.value).toBeUndefined();
  });

  test('a replay file is for the whole timeline', async () => {
    keeping.saveReplay();
    expect(keeping.stretch.value).toBeUndefined();
    await settle();
    expect(sound.files.saveReplay).toHaveBeenCalledOnce();
    expect(sound.files.saveStretch).not.toHaveBeenCalled();
    expect(text()).toBe('Saved a.json, for the whole timeline.');
  });

  test('says why it failed', async () => {
    sound.files.saveStretch.mockRejectedValue(new Error('the disk is full'));
    keeping.save('audio');
    await settle();

    expect(text()).toBe('The disk is full.');
    expect(keeping.saving.value).toBeUndefined();
  });
});
