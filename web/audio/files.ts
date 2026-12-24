import type { FinishedFile } from './messages';
import type { Folder, OpenFile } from './wasm/soundscape_wasm';

/** The folder of this page. Other pages of the same site may have their own. */
const NAME = 'soundscape';

/**
 * The browser's private files, where exports and recordings are written before they are downloaded.
 *
 * Every tab has a folder of its own there. It goes away at the first visit after the tab was closed.
 */
export class FileStorage {
  readonly #folder: FileSystemDirectoryHandle;
  #lastFile = 0;

  private constructor(folder: FileSystemDirectoryHandle) {
    this.#folder = folder;
  }

  /** Rejects with the reason if the browser has no such files, as in some private windows. */
  static async open(): Promise<FileStorage> {
    let all: FileSystemDirectoryHandle;
    try {
      const root = await navigator.storage.getDirectory();
      all = await root.getDirectoryHandle(NAME, { create: true });
    } catch (error) {
      const reason = 'this browser window cannot write files, maybe because it is private';
      throw new Error(reason, { cause: error });
    }
    const name = crypto.randomUUID();
    // Before the folder exists, so that no other tab can take it for an abandoned one.
    await holdLock(name);
    const folder = await all.getDirectoryHandle(name, { create: true });
    removeAbandoned(all).catch((error: unknown) => {
      console.warn('Cannot remove the files of an earlier visit', error);
    });
    return new FileStorage(folder);
  }

  /** Prepares a place for one export or recording. */
  createFolder(): Promise<BrowserFolder> {
    return BrowserFolder.create(() => this.#open());
  }

  async #open(): Promise<PrivateFile> {
    const name = String(++this.#lastFile);
    const handle = await this.#folder.getFileHandle(name, { create: true });
    const access = await handle.createSyncAccessHandle();
    const remove = () => this.#folder.removeEntry(name);
    return { handle, access, remove };
  }
}

/** A file that nobody but this Worker can write. */
interface PrivateFile {
  handle: FileSystemFileHandle;
  access: FileSystemSyncAccessHandle;
  remove: () => Promise<void>;
}

/**
 * The files of one export or recording.
 *
 * The engine cannot wait for a file to open, so the next one is always open before it is needed.
 */
export class BrowserFolder implements Folder {
  readonly #open: () => Promise<PrivateFile>;
  readonly #files: (PrivateFile & { name: string })[] = [];
  #next: PrivateFile | undefined;
  #opening = Promise.resolve();

  private constructor(open: () => Promise<PrivateFile>, first: PrivateFile) {
    this.#open = open;
    this.#next = first;
  }

  static async create(open: () => Promise<PrivateFile>): Promise<BrowserFolder> {
    return new BrowserFolder(open, await open());
  }

  create(name: string): OpenFile {
    const file = this.#next;
    if (!file) throw new Error('the browser did not open another file');
    this.#next = undefined;
    this.#files.push({ ...file, name });
    this.#opening = this.#prepare();
    return {
      write: (bytes, at) => {
        try {
          return file.access.write(bytes, { at });
        } catch (error) {
          throw reasonFor(error);
        }
      },
    };
  }

  async #prepare(): Promise<void> {
    try {
      this.#next = await this.#open();
    } catch (error) {
      console.warn('Cannot open another file', error);
    }
  }

  /** Closes the files and hands them over. They exist until they are removed. */
  async finish(): Promise<FinishedFile[]> {
    await this.#opening;
    this.#next?.access.close();
    await this.#next?.remove();
    this.#next = undefined;
    return Promise.all(
      this.#files.map(async ({ name, handle, access }) => {
        access.close();
        return { name, file: await handle.getFile() };
      }),
    );
  }

  async remove(): Promise<void> {
    await this.#opening;
    const files = [...this.#files, ...(this.#next ? [this.#next] : [])];
    this.#next = undefined;
    await Promise.all(
      files.map(({ access, remove }) => {
        access.close();
        return remove();
      }),
    );
  }
}

/** Removes the folders of tabs that are closed. */
async function removeAbandoned(all: FileSystemDirectoryHandle): Promise<void> {
  for await (const name of all.keys()) {
    await navigator.locks.request(lockOf(name), { ifAvailable: true }, async (lock) => {
      if (lock) await all.removeEntry(name, { recursive: true });
    });
  }
}

/** Holds a lock for as long as this Worker lives. */
function holdLock(name: string): Promise<void> {
  return new Promise((resolve, reject) => {
    navigator.locks
      .request(lockOf(name), () => {
        resolve();
        return new Promise<never>(() => undefined);
      })
      .catch(reject);
  });
}

function lockOf(folder: string): string {
  return `${NAME} files ${folder}`;
}

function reasonFor(error: unknown): unknown {
  const isFull = error instanceof DOMException && error.name === 'QuotaExceededError';
  return isFull ? new Error('the browser has no more room for files', { cause: error }) : error;
}
