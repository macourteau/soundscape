import type { BassStyle, InstrumentId, LevelRange, Mode, SoundElement } from '../../audio/messages';
import { instrumentsOf } from '../music';
import type { SceneChoice } from './adjusting';
import { allChanges, type Controls, ELEMENTS } from './controls';

/**
 * Links that carry the value of every control after their `#`, in 50 or 56 characters.
 *
 * The first character is the version. The others hold the fields that `toBits` lists, 6 bits each,
 * and the last two are a checksum. A control more or less needs another version. An instrument more
 * needs only a number: a page that does not know it refuses the link, as it refuses everything else
 * that it cannot read in full.
 *
 * Version 2 differs from version 1 only in its room for instruments. Links have it only if they
 * name one that version 1 has no room for, so that pages that know only version 1 can read the rest.
 */

/** Links lead here wherever they are copied. */
const ADDRESS = 'https://macourteau.github.io/soundscape/';

/** What a scene from a link is called. It is too long to be the name of one that was saved. */
const NAME = 'the shared scene';

// The numbers in these tables are in links that people keep. They never change, and the number of
// something that no longer exists is not given to anything else.
const ELEMENT_ORDER = [
  'noise',
  'tunedNoise',
  'drone',
  'pads',
  'bass',
  'bells',
  'leads',
  'percussion',
] as const satisfies readonly SoundElement[];
const MODES: Record<Mode, number> = {
  lydian: 0,
  major: 1,
  mixolydian: 2,
  dorian: 3,
  minor: 4,
  phrygian: 5,
};
const BASS_STYLES: Record<BassStyle, number> = { long: 0, plucked: 1 };
/**
 * Which bit says that an instrument is allowed. One that is added gets a number that no other one
 * has or had, and 67 is the highest.
 */
export const INSTRUMENT_NUMBERS: Readonly<Record<InstrumentId, number>> = {
  brown: 0,
  airy: 1,
  glassy: 2,
  slowOrgan: 3,
  softReed: 4,
  warmAnalogue: 5,
  bowedMetal: 6,
  round: 7,
  rubber: 8,
  sub: 9,
  smallGlass: 10,
  bronze: 11,
  softPluck: 12,
  glidingSine: 13,
  feltDrums: 14,
  handDrums: 15,
  paperDrums: 16,
  woodDrums: 17,
  breathingOrgan: 18,
  breathingReed: 19,
  velvet: 20,
  reedy: 21,
  glidingString: 22,
  longPluck: 23,
  sinePluck: 24,
  slowAnalogue: 25,
  feltPiano: 26,
  upright: 27,
  softStrings: 28,
  breathFlutes: 29,
  rubbedBowl: 30,
  softVibes: 31,
  singingBowl: 32,
  palmed: 33,
  hollowPipe: 34,
  softTines: 35,
  aeolian: 36,
  thumbPiano: 37,
  warmSub: 38,
  lowTines: 39,
  hollow: 40,
  nightAir: 41,
  frost: 42,
  blownBottle: 43,
  hummingString: 44,
  hollowWood: 45,
  rubbedGlass: 46,
  rosewood: 47,
  hollowHarp: 48,
  hollowGlide: 49,
  farWind: 50,
  skinDrums: 51,
  softMachine: 52,
  driftingPulse: 53,
  distantHorns: 54,
  feltUpright: 62,
  grandPiano: 63,
  electricPiano: 64,
  softUpright: 65,
};
const DIGITS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';

/** Bits of each kind of field. All fields together fill whole characters. */
const BITS = { amount: 10, tempo: 17, key: 4, mode: 4, bassStyle: 3, flag: 1 };
/**
 * Bits for instruments in each version. Those of version 2 fill whole characters.
 */
const INSTRUMENT_BITS = { 1: 32, 2: 68 };

/** A link to these settings. */
export function linkTo(controls: Controls): string {
  const allowed = ELEMENTS.flatMap((element) => controls.instruments[element]);
  const numbers = new Set(allowed.map((instrument) => INSTRUMENT_NUMBERS[instrument]));
  const version = Math.max(...numbers) < INSTRUMENT_BITS[1] ? 1 : 2;
  const sixes = toBits(controls, numbers, INSTRUMENT_BITS[version]).match(/.{6}/g) ?? [];
  const digits = [version, ...sixes.map((six) => parseInt(six, 2))];
  return `${ADDRESS}#${[...digits, ...checksum(digits)].map((digit) => DIGITS[digit]).join('')}`;
}

/** The scene in a link, or in the part of it after the `#`. None if anything about it is wrong. */
export function sceneFrom(text: string): SceneChoice | undefined {
  const fragment = text.slice(text.lastIndexOf('#') + 1).trim();
  if (!/^[\w-]{50,56}$/.test(fragment)) return undefined;
  const digits = Array.from(fragment, (character) => DIGITS.indexOf(character));
  const [content, sum] = [digits.slice(0, -2), digits.slice(-2)];
  const [version] = content;
  if (version !== 1 && version !== 2) return undefined;
  if (checksum(content).join() !== sum.join()) return undefined;
  const bits = content.slice(1).map((digit) => digit.toString(2).padStart(6, '0'));
  const controls = fromBits(bits.join(''), INSTRUMENT_BITS[version]);
  return controls && { name: NAME, controls: allChanges(controls) };
}

/** The order of the fields is part of the version. */
function toBits(controls: Controls, instruments: Set<number>, room: number): string {
  const field = (value: number, bits: number) => value.toString(2).padStart(bits, '0');
  const amount = (value: number) => field(value, BITS.amount);
  return [
    ...ELEMENT_ORDER.map((element) => controls.level[element]).flatMap(({ low, high }) => [
      amount(low),
      amount(high),
    ]),
    amount(controls.brightness),
    amount(controls.eventfulness),
    amount(controls.temperature),
    amount(controls.pulse),
    amount(controls.reverb),
    amount(controls.echo),
    field(controls.tempo, BITS.tempo),
    field(controls.key, BITS.key),
    field(MODES[controls.mode], BITS.mode),
    field(BASS_STYLES[controls.bassStyle], BITS.bassStyle),
    field(Number(controls.keyMayChange), BITS.flag),
    field(Number(controls.modeMayChange), BITS.flag),
    ...Array.from({ length: room }, (_, number) =>
      field(Number(instruments.has(number)), BITS.flag),
    ),
  ].join('');
}

function fromBits(bits: string, room: number): Controls | undefined {
  let at = 0;
  const checks: boolean[] = [];
  const field = (length: number, lowest: number, highest: number) => {
    const value = parseInt(bits.slice(at, (at += length)), 2);
    checks.push(value >= lowest && value <= highest);
    return value;
  };
  const amount = () => field(BITS.amount, 0, 1000);
  const flag = () => field(BITS.flag, 0, 1) === 1;
  const oneOf = <T extends string>(numbers: Record<T, number>, length: number) => {
    const index = Object.values(numbers).indexOf(field(length, 0, Infinity));
    checks.push(index >= 0);
    return Object.keys(numbers)[index] as T;
  };
  const range = (): LevelRange => {
    const low = amount();
    return { low, high: field(BITS.amount, low, 1000) };
  };

  const level = Object.fromEntries(
    ELEMENT_ORDER.map((element) => [element, range()]),
  ) as Controls['level'];
  // Properties are evaluated in the order in which they are written.
  const others = {
    brightness: amount(),
    eventfulness: amount(),
    temperature: amount(),
    pulse: amount(),
    reverb: amount(),
    echo: amount(),
    tempo: field(BITS.tempo, 30_000, 120_000),
    key: field(BITS.key, 0, 11),
    mode: oneOf(MODES, BITS.mode),
    bassStyle: oneOf(BASS_STYLES, BITS.bassStyle),
    keyMayChange: flag(),
    modeMayChange: flag(),
  };
  const numbers = new Set(Array.from({ length: room }, (_, number) => number).filter(() => flag()));
  checks.push(at === bits.length);
  const instruments = Object.fromEntries(
    ELEMENTS.map((element) => [
      element,
      instrumentsOf(element).filter((instrument) => numbers.delete(INSTRUMENT_NUMBERS[instrument])),
    ]),
  ) as Controls['instruments'];
  // What is left are instruments that this page does not know.
  checks.push(numbers.size === 0);
  return checks.every(Boolean) ? { level, instruments, ...others } : undefined;
}

/**
 * Two characters that change with any other one, and when two change places. The last one is never
 * `-` or `_`, which programs may leave out of a link that ends with it.
 */
function checksum(digits: number[]): [number, number] {
  const sum = digits.reduce((sum, digit) => (sum * 67 + digit) % 3967, 0);
  return [Math.floor(sum / 62), sum % 62];
}
