import type { Page } from '@playwright/test';

/**
 * Lets the page use the clipboard, which only Chromium allows a test to grant. The other browsers
 * get a stand-in. Call it before the page is opened.
 */
export async function allowClipboard(page: Page, browserName: string): Promise<void> {
  if (browserName === 'chromium') {
    await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
    return;
  }
  await page.addInitScript(() => {
    let text = '';
    const clipboard = {
      readText: () => Promise.resolve(text),
      writeText: (written: string) => {
        text = written;
        return Promise.resolve();
      },
    };
    Object.defineProperty(Navigator.prototype, 'clipboard', {
      value: clipboard,
      configurable: true,
    });
  });
}

export function readClipboard(page: Page): Promise<string> {
  return page.evaluate(() => navigator.clipboard.readText());
}

export async function writeClipboard(page: Page, text: string): Promise<void> {
  await page.evaluate((text) => navigator.clipboard.writeText(text), text);
}
