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

  say(text: string, actions: Notice['actions'] = [], stays = false): void {
    this.current.set({ id: ++lastId, text, actions, stays, isOver: false });
  }

  clear(): void {
    this.current.update((notice) => notice && { ...notice, isOver: true });
  }
}
