import { instrumentName, KEYS } from './music';
import type { ControlChange, SoundElement } from '../audio/messages';
import type { Press } from './state/timeline';
import { type Controls, middle } from './state/controls';
import type { ChangeMark } from './state/marks';

/** The name of an element inside a sentence. */
export const ELEMENT_NAMES: Record<SoundElement, string> = {
  noise: 'noise',
  tunedNoise: 'tuned noise',
  drone: 'drone',
  pads: 'pads',
  bass: 'bass',
  bells: 'bells',
  leads: 'leads',
  percussion: 'percussion',
};

const PLURALS = new Set<SoundElement>(['pads', 'bells', 'leads']);

/** The element with its verb: "bells are", "noise is". */
export function elementIs(element: SoundElement): string {
  return `${ELEMENT_NAMES[element]} ${PLURALS.has(element) ? 'are' : 'is'}`;
}

export function capital(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** Below this level, from 0 to 1, a sound counts as off in words. */
const HARDLY = 0.015;

const BRIGHTNESS = ['murky', 'dusky', 'mellow', 'bright', 'glassy'];
const EVENTFULNESS = ['very rare', 'infrequent', 'occasional', 'frequent', 'plentiful'];
const PULSE = ['free-floating', 'loose', 'swaying', 'clear'];
const AMOUNT = ['a trace', 'a touch', 'a layer', 'plenty', 'a wall'];

/** The word for a value from 0 to 1. */
function wordFor(value: number, words: readonly string[]): string {
  return words[Math.min(Math.floor(value * words.length), words.length - 1)] ?? '';
}

export const inWords = {
  brightness: (value: number) => wordFor(value, BRIGHTNESS),
  eventfulness: (value: number) => wordFor(value, EVENTFULNESS),
  pulse: (value: number) => wordFor(value, PULSE),
  noise: (level: number) => (level === 0 ? 'off' : wordFor(level, AMOUNT)),
  tempo: (beatsAMinute: number) => `${Math.round(beatsAMinute)} beats a minute`,
};

export function outOf100(value: number): string {
  return `${Math.round(value * 100)} of 100`;
}

/** How long, in the unit that is easiest to grasp. */
export function duration(seconds: number): string {
  const whole = Math.round(Math.abs(seconds));
  if (whole < 60) return `${whole} s`;
  const [minutes, rest] = [Math.floor(whole / 60), whole % 60];
  if (minutes >= 60) {
    const hours = Math.floor(minutes / 60);
    if (minutes % 60 > 0) return `${hours} h ${minutes % 60} min`;
    return hours === 1 ? '1 hour' : `${hours} hours`;
  }
  return rest > 0 && minutes < 10 ? `${minutes} min ${rest} s` : `${minutes} min`;
}

/** Time as on a stopwatch. */
export function clock(seconds: number): string {
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}

/** "a, b and c", or "a, b, c and 2 more". */
export function listed(items: string[]): string {
  if (items.length > 4) return `${items.slice(0, 3).join(', ')} and ${items.length - 3} more`;
  if (items.length < 2) return items.join('');
  return `${items.slice(0, -1).join(', ')} and ${items.at(-1)}`;
}

/** The three parts of the sentence that describes the sound. */
export function describeSound(
  controls: Controls,
  harmony: { key: number; mode: string },
): [string, string, string] {
  const { brightness, tempo, eventfulness, pulse, bassStyle, level } = controls;
  const isOn = (element: SoundElement) => middle(level[element]) >= HARDLY;

  const bed = (['drone', 'pads'] as const).filter(isOn).map((element) => ELEMENT_NAMES[element]);
  if (bed.length === 0 && isOn('tunedNoise')) bed.push('wash');
  const mood = inWords.brightness(brightness / 1000);
  const place = `${KEYS[harmony.key]} ${harmony.mode}`;
  const first = `A ${mood} ${listed(bed) || 'quiet'} in ${place},`;

  const manner =
    bassStyle === 'plucked'
      ? 'plucked'
      : pulse < 150
        ? 'floating'
        : tempo < 52_000
          ? 'slow'
          : 'steady';
  const floor = [
    ...(isOn('bass') ? [`a ${manner} bass`] : []),
    ...(isOn('percussion') ? ['percussion'] : []),
  ];
  const second = floor.length > 0 ? `with ${listed(floor)},` : 'with no bass,';

  const events = (['bells', 'leads'] as const).filter(isOn);
  const figures =
    events.length > 0
      ? `${inWords.eventfulness(eventfulness / 1000)} ${listed([...events])}, `
      : '';
  const noise = middle(level.noise);
  const amount = noise < HARDLY ? 'no added' : `${inWords.noise(noise)} of`;
  return [first, second, `${figures}and ${amount} noise.`];
}

/** What a change set, as the subject of a sentence. */
export function changedThing(change: ControlChange): string {
  if ('level' in change) return ELEMENT_NAMES[change.level.element];
  if ('instruments' in change) return `${ELEMENT_NAMES[change.instruments.element]} instrument`;
  if ('bassStyle' in change) return 'bass style';
  if ('keyMayChange' in change) return 'key may change';
  if ('modeMayChange' in change) return 'mode may change';
  return Object.keys(change)[0] ?? '';
}

function newValue(change: ControlChange): string | undefined {
  if ('brightness' in change) return inWords.brightness(change.brightness / 1000);
  if ('eventfulness' in change) return inWords.eventfulness(change.eventfulness / 1000);
  if ('temperature' in change) return `${Math.round(change.temperature / 10)}`;
  if ('tempo' in change) return inWords.tempo(change.tempo / 1000);
  if ('key' in change) return KEYS[change.key];
  if ('mode' in change) return change.mode;
  if ('level' in change && change.level.element === 'noise') {
    return inWords.noise(middle(change.level.range));
  }
  if ('instruments' in change) {
    const [only, ...others] = change.instruments.allowed;
    return only && others.length === 0 ? instrumentName(only).toLowerCase() : undefined;
  }
  return undefined;
}

export function pressedThing({ what }: Press): string {
  if (what === 'stay') return 'Stay like this';
  if (what === 'moveOn') return 'Move on';
  return what.scene;
}

/** What the listener did, for one mark on the timeline. */
export function describeMark({ pressed, changes }: ChangeMark): string {
  if (pressed) {
    const verb = typeof pressed.what === 'string' ? 'pressed' : 'chose';
    return `You ${verb} ${pressedThing(pressed)}`;
  }
  const last = changes.at(-1);
  if (!last) return '';
  const things = [...new Set(changes.map(changedThing))];
  if (things.length > 1) return `You changed ${listed(things)}`;
  const value = newValue(last);
  return `You changed ${changedThing(last)}${value ? ` to ${value}` : ''}`;
}
