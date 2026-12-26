import type { Chord, HarmonicPlan, InstrumentId, Mode, SoundElement } from '../audio/messages';

export const KEYS = ['C', 'D♭', 'D', 'E♭', 'E', 'F', 'G♭', 'G', 'A♭', 'A', 'B♭', 'B'];

/** From the brightest to the darkest. */
export const MODES: readonly Mode[] = [
  'lydian',
  'major',
  'mixolydian',
  'dorian',
  'minor',
  'phrygian',
];

/** Every instrument with its element and its name on the page. */
const INSTRUMENTS: Record<InstrumentId, readonly [SoundElement, string]> = {
  brown: ['noise', 'Brown'],
  airy: ['tunedNoise', 'Airy'],
  glassy: ['tunedNoise', 'Glassy'],
  slowOrgan: ['drone', 'Slow organ'],
  softReed: ['drone', 'Soft reed'],
  warmAnalogue: ['pads', 'Warm analogue'],
  bowedMetal: ['pads', 'Bowed metal'],
  round: ['bass', 'Round'],
  rubber: ['bass', 'Rubber'],
  sub: ['bass', 'Sub'],
  smallGlass: ['bells', 'Small glass'],
  bronze: ['bells', 'Bronze'],
  softPluck: ['leads', 'Soft pluck'],
  glidingSine: ['leads', 'Gliding sine'],
  feltDrums: ['percussion', 'Felt drums'],
  handDrums: ['percussion', 'Hand drums'],
  paperDrums: ['percussion', 'Paper drums'],
  woodDrums: ['percussion', 'Wood drums'],
  breathingOrgan: ['drone', 'Breathing organ'],
  breathingReed: ['drone', 'Breathing reed'],
  velvet: ['bass', 'Velvet'],
  reedy: ['bass', 'Reedy'],
  glidingString: ['leads', 'Gliding string'],
  longPluck: ['leads', 'Long pluck'],
  sinePluck: ['leads', 'Sine pluck'],
  slowAnalogue: ['bass', 'Slow analogue'],
  feltPiano: ['leads', 'Felt piano'],
  upright: ['bass', 'Upright'],
  softUpright: ['bass', 'Soft upright'],
  softStrings: ['pads', 'Soft strings'],
  breathFlutes: ['pads', 'Breath flutes'],
  rubbedBowl: ['drone', 'Rubbed bowl'],
  softVibes: ['bells', 'Soft vibes'],
  singingBowl: ['bells', 'Singing bowl'],
  palmed: ['bass', 'Palmed'],
  hollowPipe: ['drone', 'Hollow pipe'],
  softTines: ['leads', 'Soft tines'],
  aeolian: ['tunedNoise', 'Aeolian'],
  thumbPiano: ['leads', 'Thumb piano'],
  warmSub: ['bass', 'Warm sub'],
  lowTines: ['bass', 'Low tines'],
  hollow: ['bass', 'Hollow'],
  nightAir: ['tunedNoise', 'Night air'],
  frost: ['tunedNoise', 'Frost'],
  blownBottle: ['drone', 'Blown bottle'],
  hummingString: ['drone', 'Humming string'],
  hollowWood: ['pads', 'Hollow wood'],
  rubbedGlass: ['bells', 'Rubbed glass'],
  rosewood: ['bells', 'Rosewood'],
  hollowHarp: ['leads', 'Hollow harp'],
  hollowGlide: ['leads', 'Hollow glide'],
  farWind: ['noise', 'Far wind'],
  skinDrums: ['percussion', 'Skin drums'],
  softMachine: ['percussion', 'Soft machine'],
  driftingPulse: ['pads', 'Drifting pulse'],
  distantHorns: ['pads', 'Distant horns'],
  electricPiano: ['leads', 'Electric piano'],
  feltUpright: ['leads', 'Felt upright'],
  grandPiano: ['leads', 'Grand piano'],
};

export function instrumentName(instrument: InstrumentId): string {
  return INSTRUMENTS[instrument][1];
}

/** Every instrument that can play an element. */
export function instrumentsOf(element: SoundElement): InstrumentId[] {
  const all = Object.keys(INSTRUMENTS) as InstrumentId[];
  return all.filter((instrument) => INSTRUMENTS[instrument][0] === element);
}

/** Semitones from one pitch or pitch class up to another, without octaves. */
export function semitonesAbove(lower: number, pitch: number): number {
  return (((pitch - lower) % 12) + 12) % 12;
}

/** The usual short name of a chord, such as Dm7. */
export function chordName({ root, tones }: Chord): string {
  const has = new Set(tones.map((tone) => semitonesAbove(root, tone)));
  const minor = has.has(3);
  const third = minor || has.has(4);
  const seventh = has.has(11) ? 'maj' : has.has(10) ? '' : undefined;

  let name = (KEYS[root] ?? '?') + (minor ? 'm' : '');
  if (seventh !== undefined) {
    const highest = third && has.has(5) ? '11' : has.has(2) && third ? '9' : '7';
    name += seventh + highest;
  } else if (has.has(9)) {
    name += '6';
  }
  if (!third) {
    if (has.has(5)) return `${name}sus4`;
    if (has.has(2)) return `${name}sus2`;
    return seventh === undefined && !has.has(9) ? `${name}5` : name;
  }
  if (seventh === undefined && has.has(2)) name += has.has(9) ? '/9' : 'add9';
  return has.has(7) || !has.has(6) ? name : `${name}♭5`;
}

/** The colours of the page's harmony. */
export const HUES = 4;

/** By semitones above the key note. Chords that share most of their notes share a colour. */
const HUE_OF_DEGREE = [0, 3, 3, 2, 2, 1, 1, 2, 1, 1, 3, 3];

/** The colour of a chord, which tells where it stands in its key. */
export function chordHue({ key, chord }: HarmonicPlan): number {
  return HUE_OF_DEGREE[semitonesAbove(key, chord.root)] ?? 0;
}
