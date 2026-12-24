import type { Page } from '../src/page';
import type { ControlChange } from '../audio/messages';
import type { ScriptedSound } from './sound';

/** What the listener did before the page opens. Times are in seconds. */
export interface History {
  length: number;
  changes: { at: number; change: ControlChange }[];
  pressed: { at: number; what: 'stay' | 'moveOn' }[];
}

interface Script {
  history: History;
  /** Brings the page into its state. */
  arrange: (page: Page, sound: ScriptedSound) => void;
}

const NOTHING: History = { length: 0, changes: [], pressed: [] };

const TWENTY_MINUTES: History = {
  length: 1200,
  changes: [
    { at: 210, change: { brightness: 700 } },
    { at: 455, change: { level: { element: 'leads', range: { low: 700, high: 950 } } } },
    { at: 960, change: { level: { element: 'noise', range: { low: 500, high: 620 } } } },
  ],
  pressed: [{ at: 700, what: 'moveOn' }],
};

const AN_HOUR: History = { ...TWENTY_MINUTES, length: 3900 };

function play({ model }: Page): void {
  model.toggle();
}

/** Presses a button once the page has it, for what only the page itself knows. */
function press(name: string): void {
  const buttons = [...document.querySelectorAll('button')];
  const button = buttons.find(({ textContent }) => textContent === name);
  if (button) button.click();
  else {
    requestAnimationFrame(() => {
      press(name);
    });
  }
}

/** The states that the page can be in, and an hour for measurements. */
const SCRIPTS: Record<string, Script> = {
  first: { history: NOTHING, arrange: () => undefined },
  playing: { history: TWENTY_MINUTES, arrange: play },
  more: {
    history: TWENTY_MINUTES,
    arrange: (page) => {
      play(page);
      press('More controls');
    },
  },
  recording: {
    history: TWENTY_MINUTES,
    arrange: (page) => {
      play(page);
      page.keeping.toggleRecording();
    },
  },
  hour: { history: AN_HOUR, arrange: play },
  ask: {
    history: TWENTY_MINUTES,
    arrange: (page) => {
      play(page);
      page.seeking.to(600);
    },
  },
  stopped: {
    history: TWENTY_MINUTES,
    arrange: (page, sound) => {
      play(page);
      sound.stop();
    },
  },
  failed: {
    history: TWENTY_MINUTES,
    arrange: (page, sound) => {
      play(page);
      sound.fail(true);
    },
  },
  unreadable: {
    history: NOTHING,
    arrange: (_, sound) => {
      sound.fail(false);
    },
  },
  returned: {
    history: TWENTY_MINUTES,
    arrange: (page, sound) => {
      play(page);
      sound.seekWhileHidden(600);
    },
  },
};

export function scriptFor(state: string): Script {
  const script = SCRIPTS[state || 'first'];
  if (!script) throw new Error(`there is no script for ${state}`);
  return script;
}
