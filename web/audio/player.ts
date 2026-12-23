import { ChunkQueue } from './chunk-queue';
import type { PlayerMessage } from './messages';

/** Render calls between reports: about a quarter of a second. */
const REPORT_EVERY = 94;

/** Plays finished chunks in order. It receives the port they come from as its first message. */
class Player extends AudioWorkletProcessor {
  #queue: ChunkQueue | undefined;
  #calls = 0;

  constructor() {
    super();
    this.port.onmessage = ({ data: chunks }: MessageEvent<MessagePort>) => {
      const queue = new ChunkQueue((used) => {
        chunks.postMessage(used, [used.buffer]);
      });
      chunks.onmessage = ({ data }: MessageEvent<PlayerMessage>) => {
        if (Array.isArray(data)) queue.replace(data);
        else queue.push(data);
      };
      this.#queue = queue;
    };
  }

  process(_inputs: Float32Array[][], outputs: Float32Array[][]): boolean {
    const [left, right] = outputs[0] ?? [];
    if (this.#queue && left && right) {
      const gapBegins = this.#queue.read(left, right);
      if (!this.#queue.started) return true;
      this.#calls++;
      if (gapBegins || this.#calls % REPORT_EVERY === 0) {
        this.port.postMessage(this.#queue.report());
      }
    }
    return true;
  }
}

registerProcessor('soundscape-player', Player);
