import { expect, test } from 'vitest';
import type { SoundElement } from '../../audio/messages';
import { noteOff, noteOn } from '../testing/fakes';
import { mostNoticeable } from './noticeable';
import { scoreOf } from './score';

const bell = scoreOf([noteOn(10, 1), noteOff(12, 1)]);
const levels = (loud: Partial<Record<SoundElement, number>>) => (element: SoundElement) =>
  loud[element] ?? 0;

test('a bell that just rang draws more attention than the bed', () => {
  expect(mostNoticeable(bell, levels({ bells: 0.5, pads: 0.7 }), 13)).toEqual(['bells', 'pads']);
});

test('a bell from long ago does not', () => {
  expect(mostNoticeable(bell, levels({ bells: 0.5, pads: 0.7 }), 90)).toEqual(['pads', 'bells']);
});

test('what is planned has not been noticed, and what is off cannot be', () => {
  expect(mostNoticeable(bell, levels({ bells: 0.5, noise: 0.1 }), 9)).toEqual(['noise']);
});
