import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { TimelineStorage } from './storage';
import type { SaveRecord } from './wasm/soundscape_wasm';

type Contents = Record<string, Map<IDBValidKey, unknown>>;

/**
 * A database in memory that shows what a crash would leave behind: `states` holds its contents after
 * every transaction. As in a browser, a transaction takes effect as a whole once it has nothing left
 * to do, and in the order in which transactions began.
 */
class FakeDatabase {
  readonly states: Contents[] = [{}];
  #running = Promise.resolve();

  createObjectStore(name: string): void {
    this.#contents[name] = new Map();
  }

  get #contents(): Contents {
    return this.states.at(-1) ?? {};
  }

  transaction(scope: string | string[], mode = 'readonly'): unknown {
    const work: ((contents: Contents) => void)[] = [];
    const transaction = {
      oncomplete: undefined as (() => void) | undefined,
      objectStore: (name: string) => {
        if (![scope].flat().includes(name)) throw new Error(`${name} is not in the transaction`);
        const request = (run: (store: Map<IDBValidKey, unknown>) => unknown) => {
          const request = {
            result: undefined as unknown,
            onsuccess: undefined as (() => void) | undefined,
          };
          work.push((contents) => {
            request.result = run(contents[name] ?? new Map<IDBValidKey, unknown>());
            request.onsuccess?.();
          });
          return request;
        };
        return {
          get: (key: IDBValidKey) => request((store) => store.get(key)),
          put: (value: unknown, key: IDBValidKey) => request((store) => store.set(key, value)),
          delete: (key: IDBValidKey) => request((store) => store.delete(key)),
          clear: () =>
            request((store) => {
              store.clear();
            }),
        };
      },
    };
    this.#running = this.#running.then(async () => {
      const contents = structuredClone(this.#contents);
      while (work.length > 0) {
        work.shift()?.(contents);
        // An answer can lead to another request.
        for (let turn = 0; turn < 5; turn++) await Promise.resolve();
      }
      if (mode === 'readwrite') this.states.push(contents);
      transaction.oncomplete?.();
    });
    return transaction;
  }
}

let database: FakeDatabase;

beforeEach(() => {
  database = new FakeDatabase();
  vi.stubGlobal('navigator', {
    locks: {
      request: (_name: string, _options: object, run: () => unknown) => Promise.resolve(run()),
    },
  });
  vi.stubGlobal('indexedDB', {
    open: () => {
      const request = {
        result: database,
        onupgradeneeded: undefined as (() => void) | undefined,
        onsuccess: undefined as (() => void) | undefined,
      };
      queueMicrotask(() => {
        request.onupgradeneeded?.();
        request.onsuccess?.();
      });
      return request;
    },
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

function record(position: number, removed: number[], others: Partial<SaveRecord> = {}): SaveRecord {
  const [history, snapshot] = [Uint8Array.of(position), Uint8Array.of(position, 1)];
  return { position, history, snapshot, removed, settings: [], ...others } as unknown as SaveRecord;
}

test('a crash during a save leaves all of it or nothing', async () => {
  const storage = await TimelineStorage.open();
  await storage.write('this', record(1, []), true);
  const before = structuredClone(database.states.at(-1));
  const known = database.states.length;
  await storage.write('this', record(2, [1]), false);

  const after = database.states.at(-1);
  expect(after).not.toEqual(before);
  expect(await storage.read()).toMatchObject({ position: 2, snapshot: Uint8Array.of(2, 1) });
  for (const state of database.states.slice(known)) expect([before, after]).toContainEqual(state);

  // Another timeline takes its place in one step too.
  const next = database.states.length;
  await storage.write('this', record(0, []), true);
  const replaced = database.states.at(-1);
  expect([...(replaced?.snapshots?.keys() ?? [])]).toEqual([0]);
  for (const state of database.states.slice(next)) expect([after, replaced]).toContainEqual(state);
});

test('a timeline that is forgotten leaves only settings', async () => {
  const storage = await TimelineStorage.open();
  const save = record(1, [], { settings: [{ tempo: 90_000 }], scene: 'Still' });
  await storage.write('this', save, true);
  await storage.forget();
  const saved = await storage.read();
  expect(saved).toMatchObject({ settings: [{ tempo: 90_000 }], scene: 'Still' });
  expect([saved?.build, saved?.snapshot]).toEqual(['', undefined]);
  expect(database.states.at(-1)?.snapshots?.size).toBe(0);

  await storage.forget({ controls: [{ tempo: 50_000 }], scene: 'Deep' });
  expect(await storage.read()).toMatchObject({ settings: [{ tempo: 50_000 }], scene: 'Deep' });
});
