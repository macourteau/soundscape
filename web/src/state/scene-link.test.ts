import { describe, expect, test } from 'vitest';
import { instrumentsOf } from '../music';
import { CONTROLS } from '../testing/fakes';
import { type Controls, controlsFrom, ELEMENTS } from './controls';
import { INSTRUMENT_NUMBERS, linkTo, sceneFrom } from './scene-link';

/** What the listener would get from a link. */
function controlsIn(text: string): Controls | undefined {
  const scene = sceneFrom(text);
  return scene && controlsFrom(scene.controls ?? []);
}

/** Every level and every amount at one value, with all instruments. */
function everythingAt(value: number, others: Partial<Controls>): Controls {
  const each = <T>(of: (element: (typeof ELEMENTS)[number]) => T) =>
    Object.fromEntries(ELEMENTS.map((element) => [element, of(element)]));
  return {
    ...CONTROLS,
    level: each(() => ({ low: value, high: value })) as Controls['level'],
    instruments: each(instrumentsOf) as Controls['instruments'],
    brightness: value,
    eventfulness: value,
    temperature: value,
    pulse: value,
    reverb: value,
    echo: value,
    ...others,
  };
}

const LOWEST = everythingAt(0, { tempo: 30_000, key: 0, mode: 'lydian', modeMayChange: false });
const HIGHEST = everythingAt(1000, {
  ...{ tempo: 120_000, key: 11, mode: 'phrygian', bassStyle: 'plucked' },
  keyMayChange: true,
});

test.each([
  ['usual', CONTROLS],
  ['lowest', LOWEST],
  ['highest', HIGHEST],
])('a link holds the %s value of every control', (_, controls) => {
  expect(controlsIn(linkTo(controls))).toEqual(controls);
});

describe('a link always means the same', () => {
  const settings: Omit<Controls, 'instruments'> = {
    level: {
      noise: { low: 0, high: 1 },
      tunedNoise: { low: 20, high: 300 },
      drone: { low: 400, high: 400 },
      pads: { low: 555, high: 1000 },
      bass: { low: 610, high: 620 },
      bells: { low: 123, high: 456 },
      leads: { low: 7, high: 89 },
      percussion: { low: 0, high: 0 },
    },
    brightness: 100,
    eventfulness: 200,
    temperature: 300,
    pulse: 400,
    reverb: 500,
    echo: 600,
    tempo: 76_543,
    key: 9,
    mode: 'mixolydian',
    bassStyle: 'plucked',
    keyMayChange: true,
    modeMayChange: false,
  };

  const inVersion1: Controls['instruments'] = {
    noise: ['brown'],
    tunedNoise: ['glassy'],
    drone: ['slowOrgan', 'breathingReed'],
    pads: ['bowedMetal'],
    bass: ['round', 'sub'],
    bells: ['bronze'],
    leads: ['glidingSine'],
    percussion: ['handDrums', 'woodDrums'],
  };
  const inVersion2: Controls['instruments'] = {
    ...{ noise: [], tunedNoise: [], drone: [], percussion: [] },
    pads: ['breathFlutes'],
    bass: ['velvet', 'upright', 'palmed', 'lowTines'],
    bells: ['softVibes'],
    leads: ['glidingString', 'longPluck', 'feltPiano', 'softTines', 'thumbPiano'],
  };

  test.each([
    [1, 'BAAAQUSxkGQiv6Jimwe3IAcWQAAAZDISxkH0liVf8kazVVAAWM', inVersion1],
    [2, 'CAAAQUSxkGQiv6Jimwe3IAcWQAAAZDISxkH0liVf8kYAAAs1VQAAAANz', inVersion2],
  ])('in version %i', (_, fragment, instruments) => {
    const link = `https://macourteau.github.io/soundscape/#${fragment}`;
    expect(controlsIn(link)).toEqual({ ...settings, instruments });
    expect(linkTo({ ...settings, instruments })).toBe(link);
  });
});

test('no instrument in published links gets another number', () => {
  const published = [
    ...['brown', 'airy', 'glassy', 'slowOrgan', 'softReed', 'warmAnalogue', 'bowedMetal', 'round'],
    ...['rubber', 'sub', 'smallGlass', 'bronze', 'softPluck', 'glidingSine', 'feltDrums'],
    ...['handDrums', 'paperDrums', 'woodDrums', 'breathingOrgan', 'breathingReed'],
    ...['velvet', 'reedy', 'glidingString', 'longPluck', 'sinePluck', 'slowAnalogue'],
    ...['feltPiano', 'upright', 'softStrings', 'breathFlutes', 'rubbedBowl', 'softVibes'],
    ...['singingBowl', 'palmed', 'hollowPipe', 'softTines', 'aeolian', 'thumbPiano', 'warmSub'],
    ...['lowTines', 'hollow', 'nightAir', 'frost', 'blownBottle', 'hummingString', 'hollowWood'],
    ...['rubbedGlass', 'rosewood', 'hollowHarp', 'hollowGlide', 'farWind', 'skinDrums'],
    ...['softMachine', 'driftingPulse', 'distantHorns'],
  ];
  const numbers = Object.fromEntries(published.map((instrument, number) => [instrument, number]));
  expect(INSTRUMENT_NUMBERS).toMatchObject(numbers);
});

test.each([
  ['softVibes', 31, 50, 'bells'],
  ['singingBowl', 32, 56, 'bells'],
  ['feltUpright', 62, 56, 'leads'],
  ['grandPiano', 63, 56, 'leads'],
  ['electricPiano', 64, 56, 'leads'],
] as const)(
  'a link that names %s, with number %i, has %i characters',
  (name, number, length, element) => {
    expect(INSTRUMENT_NUMBERS[name]).toBe(number);
    const instruments = { ...CONTROLS.instruments, [element]: [name] };
    const [, fragment = ''] = linkTo({ ...CONTROLS, instruments }).split('#');

    expect(fragment).toHaveLength(length);
    expect(controlsIn(fragment)?.instruments).toEqual(instruments);
  },
);

test('only the part after the # counts, with or without space around it', () => {
  const [, fragment = ''] = linkTo(CONTROLS).split('#');

  for (const text of [
    fragment,
    `#${fragment}`,
    ` \n${fragment}\n`,
    `http://localhost:1/?a#${fragment} `,
  ]) {
    expect(controlsIn(text), text).toEqual(CONTROLS);
  }
});

describe('nothing is taken from', () => {
  const [, fragment = ''] = linkTo(CONTROLS).split('#');
  const [, longer = ''] = linkTo(HIGHEST).split('#');
  const both = [fragment, longer];

  test.each(both)('%s, cut short or with something added', (fragment) => {
    for (let length = 0; length < fragment.length; length++) {
      expect(sceneFrom(fragment.slice(0, length))).toBeUndefined();
      expect(sceneFrom(fragment.slice(length + 1))).toBeUndefined();
    }
    expect(sceneFrom(`${fragment}A`)).toBeUndefined();
    expect(sceneFrom(fragment.repeat(2))).toBeUndefined();
    expect(sceneFrom(`${fragment} and more`)).toBeUndefined();
  });

  test.each(both)('%s with any other character in any place', (fragment) => {
    for (let at = 0; at < fragment.length; at++) {
      for (const other of 'ABab09-_%é') {
        if (other === fragment[at]) continue;
        const altered = fragment.slice(0, at) + other + fragment.slice(at + 1);
        expect(sceneFrom(altered), altered).toBeUndefined();
      }
    }
    expect(sceneFrom(fragment.toLowerCase())).toBeUndefined();
  });

  test('other text', () => {
    for (const text of ['', '#', 'playing', 'https://example.org/#top', 'A'.repeat(50)]) {
      expect(sceneFrom(text)).toBeUndefined();
    }
    expect(sceneFrom('A'.repeat(1e6))).toBeUndefined();
  });

  test.each([
    ['mode', 'BPpXjIcKWJYibIJYlhwq8V6WAAABzHMaRLJYV51MBMH__AAA27'],
    ['bass style', 'BPpXjIcKWJYibIJYlhwq8V6WAAABzHMaRLJYV51MBGn__AAAcA'],
    ['instrument', 'CAAAQUSxkGQiv6Jimwe3IAcWQAAAZDISxkH0liVf8kYAAAs1VQAAABN0'],
    ['length', 'BAAAQUSxkGQiv6Jimwe3IAcWQAAAZDISxkH0liVf8kazVVAAAAAAAAes'],
  ])('a link with an unknown %s, though its checksum is right', (_, unknown) => {
    expect(sceneFrom(unknown)).toBeUndefined();
  });

  test.each<[string, Partial<Controls>]>([
    ['an amount above its range', { echo: 1001 }],
    [
      'a level that ends below its start',
      { level: { ...CONTROLS.level, bass: { low: 6, high: 5 } } },
    ],
    ['a level above its range', { level: { ...CONTROLS.level, bass: { low: 0, high: 1001 } } }],
    ['a tempo that is too slow', { tempo: 29_999 }],
    ['a tempo that is too fast', { tempo: 120_001 }],
    ['a key that does not exist', { key: 12 }],
  ])('a link with %s, though its checksum is right', (_, wrong) => {
    expect(sceneFrom(linkTo({ ...CONTROLS, ...wrong }))).toBeUndefined();
  });
});
