import { readFile } from 'node:fs/promises';
import type { Page } from './test';

/** Does something that ends in a download. Returns the name of the file and what is in it. */
export async function download(page: Page, ask: () => Promise<void>): Promise<[string, Buffer]> {
  // An export takes as long as the machine needs.
  const started = page.waitForEvent('download', { timeout: 60_000 });
  await ask();
  const file = await started;
  return [file.suggestedFilename(), await readFile(await file.path())];
}
