import type { SoundElement } from '../audio/messages.ts';
import type { Loudness } from './loudness.ts';
import type { Version } from './session.ts';
import type { TapeMemory } from './tape.ts';

/** What a Worker is asked to play. */
export interface Order {
  /** Where the JavaScript module of the engine is. */
  engine: string;
  version: Version;
  /** The element that is heard alone, or nothing for the whole mix. */
  alone: SoundElement | undefined;
  /** Whether its loudness is wanted, which takes longer than filling the tape. */
  measure: boolean;
  tape: TapeMemory;
  clock: SharedArrayBuffer;
}

export type WorkerMessage =
  /** How much of what comes before the first sound is computed, from 0 to 1. */
  | { type: 'progress'; done: number }
  /** The tape is full. */
  | { type: 'ready'; loudness: Loudness; speed: number }
  | { type: 'failed'; reason: string };
