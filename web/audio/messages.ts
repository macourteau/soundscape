import type { Command, Update } from './wasm/soundscape_wasm';

// `Element` and `Event` are also names of browser types.
export type {
  Command,
  ControlChange,
  Element as SoundElement,
  Event as SoundEvent,
  TimedEvent,
  Update,
} from './wasm/soundscape_wasm';

/** What the page sends to the session's Worker. */
export type PageMessage =
  /** Starts a timeline. Its audio goes to the player at the other end of the port. */
  | { type: 'start'; seed: number; player: MessagePort }
  /** Asks for something. The answer is a `done` or `refused` with the same id. */
  | { type: 'command'; id: number; command: Command };

/** What the session's Worker sends to the page. */
export type SessionMessage =
  /** The first audio is ready to be played. */
  | { type: 'started' }
  | { type: 'done'; id: number }
  /** The command was invalid and changed nothing. */
  | { type: 'refused'; id: number; reason: string }
  | { type: 'updates'; updates: Update[] }
  /** The session stopped working. */
  | { type: 'failed'; reason: string };
