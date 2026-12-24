import { Store } from './store';

export interface NoticeAction {
  label: string;
  run: () => void;
}

/** A message in one of the places that are reserved for them. */
export interface Notice {
  /** Counts up, so that the latest of two can be told. */
  id: number;
  text: string;
  /** Up to two, each with its own place. */
  actions: readonly (NoticeAction | undefined)[];
  /** Whether it stays until something replaces it. */
  stays: boolean;
  /** Whether it is leaving. Its text remains until it has faded out. */
  isOver: boolean;
}

let lastId = 0;

/** One place for messages. A message replaces the one before. */
export class NoticePlace {
  readonly current = new Store<Notice | undefined>(undefined);
  /** What waits for an answer. It comes back when a later message is over. */
  #open: Notice | undefined;

  say(text: string, actions: Notice['actions'] = [], stays = false): void {
    this.current.set({ id: ++lastId, text, actions, stays, isOver: false });
  }

  /** Asks for something that must not get lost, until `settle` is called. */
  ask(text: string, actions: Notice['actions']): void {
    this.say(text, actions, true);
    this.#open = this.current.value;
  }

  get isAsking(): boolean {
    return this.#open !== undefined;
  }

  settle(): void {
    this.#open = undefined;
  }

  /** Lets the message go. */
  clear(): void {
    this.current.update((notice) => this.#open ?? (notice && { ...notice, isOver: true }));
  }
}
