import type { Folder, OpenFile } from './wasm/soundscape_wasm';

/** Keeps files in memory, for tests. */
export class MemoryFolder implements Folder {
  readonly files = new Map<string, Uint8Array<ArrayBuffer>>();
  /** The most bytes that a file can hold. */
  limit = Infinity;

  create(name: string): OpenFile {
    let contents = new Uint8Array(1 << 16);
    let length = 0;
    this.files.set(name, contents.subarray(0, 0));
    return {
      write: (bytes, at) => {
        const end = at + bytes.length;
        if (end > this.limit) throw new Error('the disk is full');
        if (end > contents.length) {
          const larger = new Uint8Array(2 * end);
          larger.set(contents);
          contents = larger;
        }
        contents.set(bytes, at);
        length = Math.max(length, end);
        this.files.set(name, contents.subarray(0, length));
        return bytes.length;
      },
    };
  }

  /** The contents of a file. */
  read(name: string): Uint8Array<ArrayBuffer> {
    const contents = this.files.get(name);
    if (!contents) throw new Error(`there is no ${name}`);
    return contents;
  }
}

/** The samples of a WAV file as the engine writes them, left and right alternating. */
export function samplesOf(wav: Uint8Array): Float32Array {
  const view = new DataView(wav.buffer, wav.byteOffset, wav.byteLength);
  const text = (at: number) => String.fromCharCode(...wav.subarray(at, at + 4));
  if (text(0) !== 'RIFF' || text(8) !== 'WAVE') throw new Error('this is not a WAV file');
  let at = 12;
  while (text(at) !== 'data') at += 8 + view.getUint32(at + 4, true);
  const start = at + 8;
  const samples = new Float32Array(view.getUint32(at + 4, true) / 3);
  // The highest of three bytes carries the sign.
  return samples.map((_, index) => {
    const place = start + 3 * index;
    return (view.getUint16(place, true) + view.getInt8(place + 2) * 65_536) / 8_388_608;
  });
}
