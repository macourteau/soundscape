import { readFileSync } from 'node:fs';
import { beforeAll, expect, test, vi } from 'vitest';
import { MemoryFolder, samplesOf } from './memory-folder';
import type { FinishedFile } from './messages';
import { Recorder } from './recorder';
import { initSync } from './wasm/soundscape_wasm';

const CHUNK = 1024;

beforeAll(() => {
  const module = readFileSync(new URL('./wasm/soundscape_wasm_bg.wasm', import.meta.url));
  initSync({ module });
});

/** A folder in memory that is handed over and removed as the browser's are. */
class HandedFolder extends MemoryFolder {
  readonly remove = vi.fn(() => Promise.resolve());

  finish(): Promise<FinishedFile[]> {
    const files = [...this.files].map(([name, bytes]) => ({ name, file: new File([bytes], name) }));
    return Promise.resolve(files);
  }
}

function createRecorder() {
  const folder = new HandedFolder();
  const storage = { createFolder: () => Promise.resolve(folder) };
  const onBroken = vi.fn<(reason: unknown, files: FinishedFile[]) => void>();
  return { folder, onBroken, recorder: new Recorder(Promise.resolve(storage), onBroken) };
}

function hear(recorder: Recorder, chunks: number): void {
  for (let index = 0; index < chunks; index++) recorder.hear(new Float32Array(2 * CHUNK).fill(0.5));
}

test('a recording that cannot be written ends once, and offers what there is', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const { folder, onBroken, recorder } = createRecorder();
  await recorder.start();
  hear(recorder, 700);
  expect(onBroken).not.toHaveBeenCalled();
  folder.limit = 0;
  hear(recorder, 100);

  await vi.waitFor(() => {
    expect(onBroken).toHaveBeenCalledOnce();
  });
  const [reason, files] = onBroken.mock.lastCall ?? [];
  expect(String(reason)).toContain('the disk is full');
  const wav = new Uint8Array((await files?.[0]?.file.arrayBuffer()) ?? new ArrayBuffer());
  expect(samplesOf(wav).length).toBeGreaterThan(2 * 9 * 48_000);
  await expect(recorder.stop()).rejects.toThrow('no recording is running');
});

test('a recording whose end cannot be written says so, and offers the rest', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const { folder, onBroken, recorder } = createRecorder();
  await recorder.start();
  hear(recorder, 700);
  folder.limit = 0;
  const files = await recorder.stop();

  expect(files.map(({ name }) => name)).toEqual(['recording.wav']);
  expect(onBroken).toHaveBeenCalledOnce();
  const [reason, broken] = onBroken.mock.lastCall ?? [];
  expect(String(reason)).toMatch(/the end of the recording is missing: .*the disk is full/);
  expect(broken).toEqual(files);
});

test('the files of a recording are there until it is discarded', async () => {
  const { folder, recorder } = createRecorder();
  await recorder.start();
  await expect(recorder.start()).rejects.toThrow('running already');
  await expect(recorder.discard()).rejects.toThrow('still running');
  hear(recorder, 10);
  const [file] = await recorder.stop();
  expect(file?.name).toBe('recording.wav');
  await expect(recorder.start()).rejects.toThrow('not discarded');
  expect(folder.remove).not.toHaveBeenCalled();
  await recorder.discard();
  expect(folder.remove).toHaveBeenCalledOnce();
  await recorder.start();
});
