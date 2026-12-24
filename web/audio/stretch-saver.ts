import type { BrowserFolder, FileStorage } from './files';
import type { FinishedFile, StretchRequest } from './messages';
import type { LiveSession, StretchExport } from './wasm/soundscape_wasm';

interface Host {
  session: LiveSession;
  files: Promise<FileStorage>;
  readSnapshot: (id: number) => Promise<Uint8Array | undefined>;
  /** Gives time to `work`, soon and for as long as `hasWork` says so. */
  wake: () => void;
  /** Hears how much is done, in percent. */
  onProgress: (percent: number) => void;
}

/** Exports one stretch of the timeline at a time, in the time that playback leaves over. */
export class StretchSaver {
  readonly #host: Host;
  #abort: AbortController | undefined;
  /** Does one step of the work. Missing while there is nothing to do but to wait. */
  #step: (() => void) | undefined;
  /** What was handed over last. The browser may still be reading it. */
  #last: BrowserFolder | undefined;

  constructor(host: Host) {
    this.#host = host;
  }

  get hasWork(): boolean {
    return this.#step !== undefined;
  }

  /** Does a small part of the work. */
  work(): void {
    this.#step?.();
  }

  cancel(): void {
    this.#abort?.abort();
  }

  /** Resolves with the finished file, or without any if it is cancelled. */
  async save(stretch: StretchRequest): Promise<FinishedFile[]> {
    if (this.#abort) throw new Error('another stretch is still being saved');
    this.#abort = new AbortController();
    const { signal } = this.#abort;
    let folder: BrowserFolder | undefined;
    try {
      folder = await (await this.#host.files).createFolder();
      signal.throwIfAborted();
      await this.#export(stretch, folder, signal);
      const files = await folder.finish();
      signal.throwIfAborted();
      await this.#last?.remove();
      this.#last = folder;
      return files;
    } catch (error) {
      await folder?.remove();
      if (signal.aborted) return [];
      throw error;
    } finally {
      this.#abort = undefined;
    }
  }

  async #export(
    { from, to, format, manner }: StretchRequest,
    folder: BrowserFolder,
    signal: AbortSignal,
  ): Promise<void> {
    const { session, readSnapshot } = this.#host;
    const work = session.exportStretch(from, to, format, manner, folder);
    try {
      for (let wanted; (wanted = await this.#run(work, signal)) !== undefined; ) {
        const snapshot = await readSnapshot(wanted);
        signal.throwIfAborted();
        work.supply(wanted, snapshot);
      }
    } finally {
      work.free();
    }
  }

  /** Works until it is done, or until a snapshot is wanted. Resolves with the number of that. */
  async #run(work: StretchExport, signal: AbortSignal): Promise<number | undefined> {
    const { session, wake, onProgress } = this.#host;
    let percent: number | undefined;
    try {
      return await new Promise((resolve, reject) => {
        signal.addEventListener('abort', reject, { once: true });
        this.#step = () => {
          try {
            const step = work.work(session);
            if (percent !== work.percent) onProgress((percent = work.percent));
            if (step === 'done') resolve(undefined);
            else if (typeof step === 'object') resolve(step.load);
            else return;
          } catch (error) {
            // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
            reject(error);
          }
          this.#step = undefined;
        };
        wake();
      });
    } finally {
      this.#step = undefined;
    }
  }
}
