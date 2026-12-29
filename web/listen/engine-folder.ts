import { cpSync, existsSync, renameSync, rmSync } from 'node:fs';
import { join } from 'node:path';

const FILES = ['soundscape_wasm.js', 'soundscape_wasm_bg.wasm'];

/**
 * Whether a folder holds a whole engine. The folder alone proves nothing: what cleans cargo's
 * target folder, such as the cache of CI, can delete the files and leave the folder.
 */
export function holdsEngine(folder: string): boolean {
  return FILES.every((file) => existsSync(join(folder, file)));
}

/** Copies an engine to a folder, all of it or nothing, unless it is there already. */
export function keepEngine(from: string, to: string): void {
  if (holdsEngine(to)) return;
  const partial = `${to}.partial`;
  rmSync(partial, { recursive: true, force: true });
  cpSync(from, partial, { recursive: true });
  rmSync(to, { recursive: true, force: true });
  renameSync(partial, to);
}
