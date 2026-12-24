import type { ControlChange, SaveRecord } from './wasm/soundscape_wasm';

const NAME = 'soundscape';

/** Holds one record, under the key 0: the saved timeline without its snapshots. */
const TIMELINE = 'timeline';

/** Holds snapshots by their number. */
const SNAPSHOTS = 'snapshots';

/** How long to wait for a tab that is just closing, or for this page before a reload. */
const LOCK_WAIT_MS = 1000;

interface TimelineRecord {
  /** The engine that wrote it. Only that one can read the history and the snapshots. */
  build: string;
  settings: ControlChange[];
  /** The name of the scene they belong to, if it is known. */
  scene?: string | undefined;
  history: Uint8Array;
  position: number;
}

/** A timeline as it was saved last. */
export interface SavedTimeline extends TimelineRecord {
  /** The snapshot at its position, unless it is missing. */
  snapshot: Uint8Array | undefined;
}

/** The settings that a new timeline begins with. */
export interface Settings {
  controls: ControlChange[];
  /** The name of the scene they belong to, if it is known. */
  scene?: string | undefined;
}

/**
 * The saved timeline in the browser's database.
 *
 * Only one tab has access to it at a time. It keeps that access until it is closed.
 */
export class TimelineStorage {
  readonly #database: IDBDatabase;

  private constructor(database: IDBDatabase) {
    this.#database = database;
  }

  /** Rejects with the reason if this tab cannot use the storage. */
  static async open(): Promise<TimelineStorage> {
    await holdLock();
    const request = indexedDB.open(NAME, 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore(TIMELINE);
      request.result.createObjectStore(SNAPSHOTS);
    };
    return new TimelineStorage(await resultOf(request));
  }

  async read(): Promise<SavedTimeline | undefined> {
    const transaction = this.#database.transaction([TIMELINE, SNAPSHOTS]);
    const timeline = await get<TimelineRecord>(transaction.objectStore(TIMELINE), 0);
    if (!timeline) return undefined;
    const snapshots = transaction.objectStore(SNAPSHOTS);
    const snapshot = await get<Uint8Array>(snapshots, timeline.position);
    return { ...timeline, snapshot };
  }

  async readSnapshot(id: number): Promise<Uint8Array | undefined> {
    return get(this.#database.transaction(SNAPSHOTS).objectStore(SNAPSHOTS), id);
  }

  /**
   * Writes everything or nothing. With `replace`, what another timeline saved goes away in the
   * same step.
   */
  async write(build: string, save: SaveRecord, replace: boolean): Promise<void> {
    const [transaction, done] = this.#begin();
    const { history, position, settings, scene, snapshot } = save;
    const snapshots = transaction.objectStore(SNAPSHOTS);
    if (replace) snapshots.clear();
    if (snapshot) snapshots.put(snapshot, position);
    for (const id of save.removed) snapshots.delete(id);
    const timeline: TimelineRecord = { build, settings, scene, history, position };
    transaction.objectStore(TIMELINE).put(timeline, 0);
    await done;
  }

  /**
   * Forgets the timeline, so that the next visit begins another one with these settings, or with
   * those that were saved.
   */
  async forget(settings?: Settings): Promise<void> {
    const [transaction, done] = this.#begin();
    const timelines = transaction.objectStore(TIMELINE);
    const saved = await get<TimelineRecord>(timelines, 0);
    transaction.objectStore(SNAPSHOTS).clear();
    const kept = settings ?? { controls: saved?.settings ?? [], scene: saved?.scene };
    // No engine wrote it, so none goes on from it.
    const timeline: TimelineRecord = {
      ...{ build: '', settings: kept.controls, scene: kept.scene },
      ...{ history: new Uint8Array(), position: 0 },
    };
    timelines.put(timeline, 0);
    await done;
  }

  /** Begins to write. The promise settles once everything is written, or nothing. */
  #begin(): [IDBTransaction, Promise<void>] {
    const transaction = this.#database.transaction([TIMELINE, SNAPSHOTS], 'readwrite');
    const done = new Promise<void>((resolve, reject) => {
      transaction.oncomplete = () => {
        resolve();
      };
      transaction.onabort = () => {
        reject(transaction.error ?? new Error('the browser gave up saving'));
      };
    });
    return [transaction, done];
  }
}

/** Takes the storage for this tab alone. The browser gives it back when the tab is closed. */
function holdLock(): Promise<void> {
  return new Promise((resolve, reject) => {
    const signal = AbortSignal.timeout(LOCK_WAIT_MS);
    navigator.locks
      .request(NAME, { signal }, () => {
        resolve();
        return new Promise<never>(() => undefined);
      })
      .catch((error: unknown) => {
        reject(signal.aborted ? new Error('Soundscape is open in another tab') : toError(error));
      });
  });
}

function get<T>(store: IDBObjectStore, key: number): Promise<T | undefined> {
  return resultOf(store.get(key) as IDBRequest<T | undefined>);
}

function resultOf<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => {
      resolve(request.result);
    };
    request.onerror = () => {
      reject(request.error ?? new Error('the browser storage does not answer'));
    };
  });
}

function toError(error: unknown): Error {
  return error instanceof Error ? error : new Error(String(error));
}
