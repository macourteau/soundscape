import { Playhead } from '../audio/playhead';
import { instrumentsOf } from '../src/music';
import type {
  Command,
  ControlChange,
  LoggedChange,
  Moment,
  Offer,
  SceneMark,
  SeekChoice,
  SoundElement,
  Temperature,
  Timeline,
  Update,
} from '../audio/messages';
import { type Files, SAMPLE_RATE, type Sound, type SoundListener } from '../src/session/sound';
import type { SceneChoice } from '../src/state/adjusting';
import {
  allChanges,
  controlName,
  type Controls,
  ELEMENTS,
  withChange,
} from '../src/state/controls';
import type { Press } from '../src/state/timeline';
import { Branch } from './branch';
import type { History } from './states';

/** Frames that are produced before they are heard, as in the real session. */
const LEAD = 10 * 1024;

/** Milliseconds between two looks at the clock. */
const STEP = 50;

const EVERYDAY: Controls = {
  level: {
    noise: { low: 250, high: 350 },
    tunedNoise: { low: 200, high: 450 },
    drone: { low: 600, high: 600 },
    pads: { low: 550, high: 800 },
    bass: { low: 600, high: 600 },
    bells: { low: 450, high: 700 },
    leads: { low: 350, high: 600 },
    percussion: { low: 0, high: 0 },
  },
  instruments: Object.fromEntries(
    ELEMENTS.map((element) => [element, instrumentsOf(element)]),
  ) as Controls['instruments'],
  brightness: 460,
  tempo: 60_000,
  eventfulness: 460,
  temperature: 420,
  pulse: 300,
  bassStyle: 'long',
  key: 2,
  mode: 'dorian',
  keyMayChange: false,
  modeMayChange: true,
  reverb: 600,
  echo: 350,
};

/** What sets the other scenes apart, for as far as the page shows it. */
const SCENES: Partial<Record<string, ControlChange[]>> = {
  Everyday: [],
  Still: [{ brightness: 340 }, { tempo: 52_000 }, { eventfulness: 100 }, level('leads', 0, 0)],
  Pulse: [{ brightness: 550 }, { tempo: 76_000 }, { pulse: 850 }, { bassStyle: 'plucked' }],
  Glass: [{ brightness: 820 }, { eventfulness: 720 }, level('bells', 650, 900)],
  Deep: [{ brightness: 120 }, { tempo: 46_000 }, level('bass', 850, 850)],
  Cover: [{ brightness: 400 }, level('noise', 800, 860), level('leads', 0, 0)],
};

/** Where the last seek started. */
interface Origin {
  time: number;
  controls: Controls;
  /** Set once playback has left the branch. */
  branch: Branch | undefined;
  /** The controls at the target, for as long as a late choice is possible. */
  earlier: Controls | undefined;
}

/**
 * Stands in for the session and the player: it sends the same messages at the same moments, about
 * music that is made up. It makes no sound.
 */
export class ScriptedSound implements Sound {
  readonly files: Files = createFiles();
  readonly #listener: SoundListener;
  #controls = EVERYDAY;
  #branch: Branch;
  /** The next moment to produce, and the frames produced so far. */
  #time = 0;
  #frame = 0;
  #origin: Origin | undefined;
  #seek: { target: number; choice: SeekChoice | undefined; unasked: boolean } | undefined;
  #scene = 'Everyday';
  #beforeScene: { name: string; controls: Controls } | undefined;
  #temperature: Temperature = { now: 420 };
  /** When playback began, on the page's clock, if it is not paused. */
  #since: number | undefined;
  /** Frames that had been heard then. */
  #heardBefore = 0;
  readonly #head = new Playhead();

  constructor(listener: SoundListener, history: History) {
    this.#listener = listener;
    this.#branch = Branch.withHistory(EVERYDAY, history);
    this.#controls = this.#branch.changes.reduce(
      (controls, { change }) => withChange(controls, change),
      EVERYDAY,
    );
    this.#time = this.#branch.end;
    // The messages of a real session arrive after the page has been put together.
    queueMicrotask(() => {
      listener.onStart('new');
      this.#tell(
        { timeline: timelineOf(this.#branch) },
        { controls: allChanges(this.#controls) },
        { moved: { frame: 0, time: this.#time, dropped: false } },
        { planned: { from: this.#time, events: this.#branch.coming } },
        { reach: { earliest: Math.max(0, this.#time - 3600 * SAMPLE_RATE), saved: true } },
        { scene: { name: this.#scene, changing: false } },
        { temperature: this.#temperature },
      );
      this.#produce();
    });
    setInterval(() => {
      this.#produce();
    }, STEP);
  }

  get playedFrames(): number {
    this.#listen();
    return this.#head.playedFrames;
  }

  get position(): number {
    this.#listen();
    return this.#head.position;
  }

  get destination(): number {
    this.#listen();
    return this.#head.destination;
  }

  /** Lets time pass, as far as the clock says that something was heard. */
  #listen(): void {
    if (this.#since === undefined) return;
    const heard = ((performance.now() - this.#since) / 1000) * SAMPLE_RATE;
    this.#head.advanceTo(Math.round(this.#heardBefore + heard));
  }

  play(): Promise<void> {
    this.#heardBefore = this.#head.playedFrames;
    this.#since = performance.now();
    return Promise.resolve();
  }

  pause(): Promise<void> {
    this.#heardBefore = this.playedFrames;
    this.#since = undefined;
    return Promise.resolve();
  }

  setVolume(): void {
    // There is nothing to hear.
  }

  send(command: Command): Promise<void> {
    return new Promise((resolve, reject) => {
      // An answer from a Worker never comes at once.
      setTimeout(() => {
        try {
          this.#execute(command);
          resolve();
        } catch (error) {
          // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-assertion
          reject(error as Error);
        }
      }, 5);
    });
  }

  forget(): Promise<void> {
    return Promise.resolve();
  }

  /** Stops as if the audio device had failed. */
  stop(): void {
    void this.pause();
    this.#listener.onStopped();
  }

  /** Stops working, with a report or without. */
  fail(canReport: boolean): void {
    this.#since = undefined;
    const reason = 'the script says so';
    const saveReport = () => Promise.resolve('soundscape-2026-01-05-0907.json');
    this.#listener.onFailure(canReport ? { reason, saveReport } : { reason });
  }

  /** What a media key does while the tab is hidden, from a moment in seconds. */
  seekWhileHidden(seconds: number): void {
    this.#ask(seconds * SAMPLE_RATE, true);
  }

  #execute(command: Command): void {
    if (command === 'cancelSeek') {
      this.#seek = undefined;
      this.#tell({ seek: null });
    } else if (command === 'return') {
      this.#goHome();
    } else if (command === 'cancelSceneChange') {
      this.#cancelSceneChange();
    } else if (command === 'stayLikeThis') {
      this.#press('stay');
      this.#warm({ now: 60, holdsUntil: this.#time + 900 * SAMPLE_RATE });
    } else if (command === 'moveOn') {
      this.#press('moveOn');
      this.#warm({ now: Math.min(1000, this.#controls.temperature + 420) });
    } else if ('changeScene' in command) {
      this.#changeScene(command.changeScene);
    } else if ('setControl' in command) {
      this.#set([command.setControl]);
    } else if ('seek' in command) {
      this.#ask(command.seek.to, command.seek.hidden);
    } else if ('choose' in command) {
      this.#choose(command.choose);
    }
  }

  #ask(to: number, hidden: boolean): void {
    const target = Math.min(Math.max(0, to), this.#branch.end);
    const { changes, pressed } = this.#branch;
    const hasChanges = [...changes, ...pressed].some(({ time }) => time > target);
    const choice = hasChanges && !hidden ? undefined : 'replayChanges';
    this.#seek = { target, choice, unasked: hidden && hasChanges };
    this.#tell({ seek: { target, asking: choice === undefined, percent: 0 } });
    if (choice) this.#move();
  }

  #choose(choice: SeekChoice): void {
    if (this.#seek && !this.#seek.choice) {
      this.#seek.choice = choice;
      this.#move();
      return;
    }
    const origin = this.#origin;
    if (!origin?.earlier) throw new Error('there is no choice to make');
    const { earlier } = origin;
    origin.earlier = undefined;
    if (choice === 'keepCurrent') this.#settle(origin.controls);
    if (choice === 'restoreEarlier') this.#settle(earlier);
    this.#tell({ offer: this.#offer() ?? null });
  }

  /** Carries out the seek. Playback goes on at its target. */
  #move(): void {
    const seek = this.#seek;
    if (!seek?.choice) return;
    this.#seek = undefined;
    const current = this.#controls;
    const earlier = this.#branch.changes
      .filter(({ time }) => time < seek.target)
      .reduce((controls, { change }) => withChange(controls, change), EVERYDAY);
    this.#origin ??= {
      ...{ time: this.#time, controls: current, branch: undefined },
      earlier: seek.unasked ? earlier : undefined,
    };
    this.#jump(seek.target);
    this.#branch.waiting = this.#branch.changes.filter(({ time }) => time >= seek.target);
    this.#show(earlier);
    if (seek.choice === 'keepCurrent') this.#settle(current);
    if (seek.choice === 'restoreEarlier') this.#settle(earlier);
    this.#tell({ seek: null }, { offer: this.#offer() ?? null });
  }

  #goHome(): void {
    const origin = this.#origin;
    if (!origin) throw new Error('there is nowhere to return to');
    this.#origin = undefined;
    this.#jump(origin.time);
    if (origin.branch) {
      this.#branch = origin.branch;
      this.#tell({ timeline: timelineOf(this.#branch) });
    }
    this.#branch.waiting = [];
    this.#show(origin.controls);
    this.#tell({ offer: null });
  }

  #jump(time: number): void {
    const isPaused = this.#since === undefined;
    this.#time = time;
    this.#tell({ moved: { frame: this.#frame, time, dropped: isPaused } });
  }

  #offer(): Offer | undefined {
    const origin = this.#origin;
    return origin && { origin: origin.time, choices: origin.earlier !== undefined };
  }

  #set(changes: ControlChange[]): void {
    this.#depart();
    const time = this.#time;
    const names = new Set(changes.map(controlName));
    this.#branch.waiting = this.#branch.waiting.filter(({ change }) => {
      return !names.has(controlName(change));
    });
    for (const change of changes) {
      this.#branch.changes.push({ time, change });
      this.#tell({ change: { time, change: { set: change } } });
    }
    this.#show(changes.reduce(withChange, this.#controls));
    this.#branch.replan();
    this.#branch.compose(this.#controls);
    this.#tellPlan();
  }

  #settle(controls: Controls): void {
    this.#branch.waiting = [];
    this.#set(differences(this.#controls, controls));
  }

  #show(controls: Controls): void {
    const changes = differences(this.#controls, controls);
    this.#controls = controls;
    if (changes.length > 0) this.#tell({ controls: changes });
    if (this.#temperature.now !== controls.temperature) {
      this.#temperature = { ...this.#temperature, now: controls.temperature };
      this.#tell({ temperature: this.#temperature });
    }
  }

  /** Starts a branch here, if there is recorded time after this moment. */
  #depart(): void {
    if (this.#time >= this.#branch.end) return;
    if (this.#origin) this.#origin.branch ??= this.#branch;
    this.#branch = this.#branch.cutAt(this.#time);
    this.#tell({ cut: this.#time });
  }

  /** Plays on until the usual lead over the listener is reached. */
  #produce(): void {
    const frames = this.playedFrames + LEAD - this.#frame;
    if (frames > 0) {
      const from = this.#time;
      const to = from + frames;
      const due = this.#branch.waiting.filter(({ time }) => time < to);
      if (due.length > 0) {
        this.#branch.waiting = this.#branch.waiting.filter(({ time }) => time >= to);
        this.#show(due.reduce((all, { change }) => withChange(all, change), this.#controls));
      }
      this.#time = to;
      this.#frame += frames;
      if (to > this.#branch.end) {
        const { events, levels } = this.#branch.play(this.#controls, to);
        this.#tell(...events.map((event) => ({ event })), ...levels.map((levels) => ({ levels })));
      }
      if (this.#origin && to >= this.#origin.time) {
        this.#origin = undefined;
        this.#tell({ offer: null });
      }
    }
    if (this.#branch.compose(this.#controls)) this.#tellPlan();
  }

  #tellPlan(): void {
    this.#tell({ planned: { from: this.#branch.end, events: this.#branch.coming } });
  }

  #tell(...updates: Update[]): void {
    for (const update of updates) {
      if (typeof update === 'object' && ('moved' in update || 'seek' in update)) {
        this.#head.follow(update);
      }
    }
    this.#listener.onUpdates(structuredClone(updates));
  }

  #press(what: Press['what']): void {
    this.#depart();
    const pressed = { time: this.#time, what };
    this.#branch.pressed.push(pressed);
    if (typeof what === 'object') this.#tell({ sceneMark: sceneMarkOf(pressed.time, what.scene) });
    else this.#tell({ change: courseOf(pressed.time, what) });
  }

  #warm(temperature: Temperature): void {
    this.#temperature = temperature;
    this.#tell({ temperature });
  }

  #changeScene({ name, controls }: SceneChoice): void {
    this.#beforeScene = { name: this.#scene, controls: this.#controls };
    this.#press({ scene: name });
    const changes = controls ?? SCENES[name] ?? [];
    this.#toScene(name, changes.reduce(withChange, EVERYDAY));
  }

  #cancelSceneChange(): void {
    const before = this.#beforeScene;
    if (!before) throw new Error('no scene change is under way');
    this.#beforeScene = undefined;
    this.#press({ scene: before.name });
    this.#toScene(before.name, before.controls);
  }

  /** Scene changes take no time here, but can be cancelled until the next one. */
  #toScene(name: string, controls: Controls): void {
    this.#scene = name;
    this.#tell({ scene: { name, changing: this.#beforeScene !== undefined } });
    this.#set(differences(this.#controls, controls));
  }
}

/** Pretends to write files, about as fast as the session does. */
function createFiles(): Files {
  const done = () => Promise.resolve();
  let abort = new AbortController();
  return {
    startRecording: done,
    stopRecording: done,
    downloadRecording: done,
    discardRecording: done,
    saveStretch: async ({ format }, onProgress) => {
      const { signal } = (abort = new AbortController());
      for (let percent = 0; percent <= 100; percent += 5) {
        onProgress(percent);
        await new Promise((resolve) => setTimeout(resolve, 75));
        if (signal.aborted) return undefined;
      }
      return `soundscape-2026-01-05-0907.${format === 'midi' ? 'mid' : 'wav'}`;
    },
    cancelSaving: () => {
      abort.abort();
      return done();
    },
    saveReplay: () => Promise.resolve('soundscape-2026-01-05-0907.json'),
  };
}

function timelineOf({ end, events, changes, levels, pressed }: Branch): Timeline {
  const logged: LoggedChange[] = changes.map(({ time, change }) => ({
    time,
    change: { set: change },
  }));
  const scenes: SceneMark[] = [];
  for (const { time, what } of pressed) {
    if (typeof what === 'object') scenes.push(sceneMarkOf(time, what.scene));
    else logged.push(courseOf(time, what));
  }
  logged.sort((a, b) => a.time - b.time);
  return { end, events, changes: logged, levels, scenes };
}

function sceneMarkOf(time: number, name: string): SceneMark {
  return { time, name };
}

/** The page shows when a button was pressed, but not what the music was like then. */
function courseOf(time: number, what: 'stay' | 'moveOn'): LoggedChange {
  const chord = { root: 2, tones: [2, 5, 9, 0] };
  const moment: Moment = { time, key: 2, mode: 'dorian', chord, instruments: [] };
  return { time, change: { course: what === 'stay' ? { stay: moment } : { moveOn: moment } } };
}

/** The changes that lead from one set of values to another. */
function differences(from: Controls, to: Controls): ControlChange[] {
  const before = allChanges(from).map((change) => JSON.stringify(change));
  return allChanges(to).filter((change) => !before.includes(JSON.stringify(change)));
}

function level(element: SoundElement, low: number, high: number): ControlChange {
  return { level: { element, range: { low, high } } };
}
