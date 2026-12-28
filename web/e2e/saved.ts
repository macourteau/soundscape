import { expect, type Page } from '@playwright/test';

/** Saves a timeline of three minutes with a change of tempo after half of them. Needs `DEV_PAGE`. */
export async function saveTimeline(page: Page): Promise<void> {
  await page.getByRole('button', { name: /^Save a timeline/ }).click();
  await expect(page.locator('#prepared')).toContainText('done', { timeout: 30_000 });
}

/** Makes the saved timeline look like the work of another engine. */
export async function pretendEngineUpdate(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const request = <T>(request: IDBRequest<T>) =>
      new Promise<T>((resolve, reject) => {
        request.onsuccess = () => {
          resolve(request.result);
        };
        request.onerror = () => {
          reject(new Error('no answer'));
        };
      });
    const database = await request(indexedDB.open('soundscape'));
    const store = database.transaction('timeline', 'readwrite').objectStore('timeline');
    const saved = await request(store.get(0) as IDBRequest<object>);
    await request(store.put({ ...saved, build: 'another' }, 0));
    database.close();
  });
}

/** Saves what the first version of the database held: a timeline and copies of the whole engine. */
export async function saveAsFirstVersion(page: Page): Promise<void> {
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const request = indexedDB.open('soundscape', 1);
        request.onupgradeneeded = () => {
          const { result: database } = request;
          const timeline = {
            ...{ build: 'another', settings: [{ tempo: 90_000 }], scene: 'Everyday' },
            ...{ history: Uint8Array.of(1), position: 0 },
          };
          database.createObjectStore('timeline').put(timeline, 0);
          database.createObjectStore('snapshots').put(new Uint8Array(1_000_000), 0);
        };
        request.onsuccess = () => {
          request.result.close();
          resolve();
        };
        request.onerror = () => {
          reject(new Error('no answer'));
        };
      }),
  );
}

/** What the database consists of. */
export async function storesOf(page: Page): Promise<string[]> {
  return page.evaluate(
    () =>
      new Promise<string[]>((resolve, reject) => {
        const request = indexedDB.open('soundscape');
        request.onsuccess = () => {
          const names = Array.from(request.result.objectStoreNames);
          request.result.close();
          resolve(names);
        };
        request.onerror = () => {
          reject(new Error('no answer'));
        };
      }),
  );
}

/** Pretends that the tab is hidden, or visible again. */
export async function setHidden(page: Page, isHidden: boolean): Promise<void> {
  await page.evaluate((value) => {
    Object.defineProperty(document, 'hidden', { value, configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
  }, isHidden);
}
