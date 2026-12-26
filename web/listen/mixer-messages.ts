import type { Wish } from './mixer.ts';
import type { TapeMemory } from './tape.ts';

/** A deck, as it travels to the thread that plays it. */
export interface DeckMemory {
  tapes: TapeMemory[];
  gains: number[];
  clock: SharedArrayBuffer;
}

export type MixerRequest =
  | { type: 'load'; deck: DeckMemory | undefined }
  | { type: 'wish'; wish: Wish }
  | { type: 'jump'; to: number };
