import type {
  BassStyle,
  ControlChange,
  InstrumentId,
  LevelRange,
  Mode,
  SoundElement,
} from '../../audio/messages';

/** In the order in which the session lists levels. */
export const ELEMENTS = [
  'noise',
  'tunedNoise',
  'drone',
  'pads',
  'bass',
  'bells',
  'leads',
  'percussion',
] as const satisfies readonly SoundElement[];

/** The value of every control. */
export interface Controls {
  level: Record<SoundElement, LevelRange>;
  instruments: Record<SoundElement, InstrumentId[]>;
  brightness: number;
  tempo: number;
  eventfulness: number;
  temperature: number;
  pulse: number;
  bassStyle: BassStyle;
  key: number;
  mode: Mode;
  keyMayChange: boolean;
  modeMayChange: boolean;
  reverb: number;
  echo: number;
}

/** Controls that have a single value from 0 to 1000. */
export type AmountControl =
  'brightness' | 'eventfulness' | 'temperature' | 'pulse' | 'reverb' | 'echo';

export function withChange(controls: Controls, change: ControlChange): Controls {
  if ('level' in change) {
    const { element, range } = change.level;
    return { ...controls, level: { ...controls.level, [element]: range } };
  }
  if ('instruments' in change) {
    const { element, allowed } = change.instruments;
    return { ...controls, instruments: { ...controls.instruments, [element]: allowed } };
  }
  // Every other change is named like its control.
  return { ...controls, ...change };
}

/** The changes that set every control to its value. */
export function allChanges({ level, instruments, ...others }: Controls): ControlChange[] {
  return [
    ...ELEMENTS.map((element) => ({ level: { element, range: level[element] } })),
    // An element without any instrument cannot be given that as a choice.
    ...ELEMENTS.filter((element) => instruments[element].length > 0).map((element) => ({
      instruments: { element, allowed: instruments[element] },
    })),
    ...Object.entries(others).map(([name, value]) => ({ [name]: value }) as ControlChange),
  ];
}

/**
 * Controls from the changes that set all of them. An element without a word about its instruments
 * has none.
 */
export function controlsFrom(changes: ControlChange[]): Controls {
  const instruments = Object.fromEntries(ELEMENTS.map((element) => [element, []]));
  const nothing = { level: {}, instruments } as unknown as Controls;
  return changes.reduce(withChange, nothing);
}

/** Which control a change sets. Every element has its own level and its own instruments. */
export type ControlName =
  | `level ${SoundElement}`
  | `instruments ${SoundElement}`
  | Exclude<keyof Controls, 'level' | 'instruments'>;

export function controlName(change: ControlChange): ControlName {
  if ('level' in change) return `level ${change.level.element}`;
  if ('instruments' in change) return `instruments ${change.instruments.element}`;
  return Object.keys(change)[0] as ControlName;
}

/** Whether a control only shapes the sound, so that a change leaves every note as it is. */
export function keepsNotes(change: ControlChange): boolean {
  if ('level' in change) return change.level.range.high > 0;
  return 'brightness' in change || 'reverb' in change || 'echo' in change;
}

/** The middle of a range, from 0 to 1. */
export function middle({ low, high }: LevelRange): number {
  return (low + high) / 2000;
}

/** A range of the same width around another middle, narrower where it would leave the scale. */
export function rangeAround(middle: number, width: number): LevelRange {
  const reach = Math.min(width / 2, middle, 1 - middle);
  return {
    low: Math.round((middle - reach) * 1000),
    high: Math.round((middle + reach) * 1000),
  };
}
