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

/** Pretends that the tab is hidden, or visible again. */
export async function setHidden(page: Page, isHidden: boolean): Promise<void> {
  await page.evaluate((value) => {
    Object.defineProperty(document, 'hidden', { value, configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
  }, isHidden);
}
