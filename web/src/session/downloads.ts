import type { FinishedFile } from '../../audio/messages';
import type { Playback } from '../../audio/playback';
import type { Files } from './sound';

/** Milliseconds between two downloads. Browsers drop one of two that begin at the same time. */
const APART = 500;

/** Files of the session, which the browser saves as downloads. */
export class Downloads implements Files {
  readonly #playback: Playback;
  #recording: FinishedFile[] = [];

  constructor(playback: Playback) {
    this.#playback = playback;
  }

  startRecording(onBroken: (reason: string) => void): Promise<void> {
    this.#recording = [];
    return this.#playback.startRecording((reason, files) => {
      this.#recording = files;
      onBroken(reason);
    });
  }

  async stopRecording(): Promise<void> {
    this.#recording = await this.#playback.stopRecording();
  }

  async downloadRecording(): Promise<void> {
    if (this.#recording.length === 0) throw new Error('nothing was recorded');
    await download(this.#recording);
  }

  discardRecording(): Promise<void> {
    this.#recording = [];
    return this.#playback.discardRecording();
  }

  async saveStretch(
    ...[stretch, onProgress]: Parameters<Files['saveStretch']>
  ): Promise<string | undefined> {
    return download(await this.#playback.save(stretch, onProgress));
  }

  cancelSaving(): Promise<void> {
    return this.#playback.cancelSaving();
  }

  async saveReplay(): Promise<string> {
    return (await download(await this.#playback.saveReplay())) ?? '';
  }
}

/** Hands files to the browser to be saved. Resolves with the name of the first. */
export async function download(files: FinishedFile[]): Promise<string | undefined> {
  const now = new Date();
  const names = files.map(({ name }) => downloadName(name, now));
  for (const [index, { file }] of files.entries()) {
    if (index > 0) await new Promise((resolve) => setTimeout(resolve, APART));
    const link = document.createElement('a');
    // It is not revoked, because nobody knows when the browser has read it. It takes no memory:
    // the file stays where it is.
    link.href = URL.createObjectURL(file);
    link.download = names[index] ?? '';
    link.click();
  }
  return names[0];
}

/** What a file is called in the folder for downloads: `mix-2.wav` becomes `soundscape-…-2.wav`. */
export function downloadName(name: string, now: Date): string {
  const two = (value: number) => String(value).padStart(2, '0');
  const day = [now.getFullYear(), two(now.getMonth() + 1), two(now.getDate())];
  const time = two(now.getHours()) + two(now.getMinutes());
  return name.replace(/^[a-z]+/, ['soundscape', ...day, time].join('-'));
}
