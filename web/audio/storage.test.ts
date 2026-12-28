import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { TimelineStorage } from './storage';
import type { SaveRecord } from './wasm/soundscape_wasm';

type Contents = Record<string, Map<IDBValidKey, unknown>>;

/**
 * A database in memory. As in a browser, a transaction takes effect as a whole once it has nothing
 * left to do, and in the order in which transactions began.
 */
class FakeDatabase {
  #contents: Contents = {};
  #running = Promise.resolve();

  createObjectStore(name: string): void {
    this.#contents[name] = new Map();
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
      if (mode === 'readwrite') this.#contents = contents;
      transaction.oncomplete?.();
    });
    return transaction;
  }
}

beforeEach(() => {
  const database = new FakeDatabase();
  vi.stubGlobal('navigator', {
    locks: {
      request: (_name: string, _options: object, run: () => unknown) => Promise.resolve(run()),
    },
  });
  vi.stubGlobal('indexedDB', {
    open: () => {
      const request = {
        result: database,
        onupgradeneeded: undefined as ((event: { oldVersion: number }) => void) | undefined,
        onsuccess: undefined as (() => void) | undefined,
      };
      queueMicrotask(() => {
        request.onupgradeneeded?.({ oldVersion: 0 });
        request.onsuccess?.();
      });
      return request;
    },
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

test('a timeline takes the place of the one before, and leaves its settings if forgotten', async () => {
  const storage = await TimelineStorage.open();
  expect(await storage.read()).toBeUndefined();
  const save = (history: number, others: Partial<SaveRecord> = {}) =>
    storage.write('this', {
      ...{ history: Uint8Array.of(history), settings: [], ...others },
    } as unknown as SaveRecord);
  await save(1);
  await save(2, { settings: [{ tempo: 90_000 }], scene: 'Still' });
  const settings = { settings: [{ tempo: 90_000 }], scene: 'Still' };
  expect(await storage.read()).toEqual({ build: 'this', history: Uint8Array.of(2), ...settings });

  await storage.forget();
  expect(await storage.read()).toEqual({ build: '', history: new Uint8Array(), ...settings });

  await storage.forget({ controls: [{ tempo: 50_000 }], scene: 'Deep' });
  expect(await storage.read()).toMatchObject({ settings: [{ tempo: 50_000 }], scene: 'Deep' });
});
