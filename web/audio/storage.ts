import type { ControlChange, SaveRecord } from './wasm/soundscape_wasm';

const NAME = 'soundscape';

/** Holds one record, under the key 0: the saved timeline. */
const TIMELINE = 'timeline';

/** The first version of the database had copies of the whole engine here, up to 180 MB. */
const SNAPSHOTS = 'snapshots';

/** How long to wait for a tab that is just closing, or for this page before a reload. */
const LOCK_WAIT_MS = 1000;

/** A timeline as it was saved last. */
export interface SavedTimeline {
  /** The engine that wrote it. Only that one can read the history. */
  build: string;
  settings: ControlChange[];
  /** The name of the scene they belong to, if it is known. */
  scene?: string | undefined;
  history: Uint8Array;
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
    // Never lower than in any page that was published: a browser that has opened a later version
    // refuses an earlier one. So whoever takes this change back has to keep the number.
    const request = indexedDB.open(NAME, 2);
    request.onupgradeneeded = ({ oldVersion }) => {
      if (oldVersion === 1) request.result.deleteObjectStore(SNAPSHOTS);
      else request.result.createObjectStore(TIMELINE);
    };
    return new TimelineStorage(await resultOf(request));
  }

  async read(): Promise<SavedTimeline | undefined> {
    const store = this.#database.transaction(TIMELINE).objectStore(TIMELINE);
    return resultOf(store.get(0) as IDBRequest<SavedTimeline | undefined>);
  }

  /** Writes a timeline in place of the one before. */
  async write(build: string, { history, settings, scene }: SaveRecord): Promise<void> {
    await this.#put({ build, settings, scene, history });
  }

  /**
   * Forgets the timeline, so that the next visit begins another one with these settings, or with
   * those that were saved.
   */
  async forget(settings?: Settings): Promise<void> {
    const saved = await this.read();
    const kept = settings ?? { controls: saved?.settings ?? [], scene: saved?.scene };
    const history = new Uint8Array();
    // No engine wrote it, so none goes on from it.
    await this.#put({ build: '', settings: kept.controls, scene: kept.scene, history });
  }

  /** Resolves once everything is written. If that fails, what was there before stays. */
  #put(timeline: SavedTimeline): Promise<void> {
    const transaction = this.#database.transaction(TIMELINE, 'readwrite');
    transaction.objectStore(TIMELINE).put(timeline, 0);
    return new Promise((resolve, reject) => {
      transaction.oncomplete = () => {
        resolve();
      };
      transaction.onabort = () => {
        reject(transaction.error ?? new Error('the browser gave up saving'));
      };
    });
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
