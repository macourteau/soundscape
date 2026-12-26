import { Mixer } from './mixer.ts';
import type { MixerRequest } from './mixer-messages.ts';
import { Clock, Tape } from './tape.ts';

/** Calls between two reports: about a tenth of a second. */
const REPORT_EVERY = 37;

/** Runs the mixer in the thread that plays. */
class ListeningMixer extends AudioWorkletProcessor {
  readonly #mixer = new Mixer();
  #calls = 0;

  constructor() {
    super();
    this.port.onmessage = ({ data }: MessageEvent<MixerRequest>) => {
      switch (data.type) {
        case 'load':
          this.#mixer.load(
            data.deck && {
              tapes: data.deck.tapes.map((memory) => new Tape(memory)),
              gains: data.deck.gains,
              clock: new Clock(data.deck.clock),
            },
          );
          break;
        case 'wish':
          this.#mixer.wish(data.wish);
          break;
        case 'jump':
          this.#mixer.jump(data.to);
          break;
      }
    };
  }

  process(_inputs: Float32Array[][], outputs: Float32Array[][]): boolean {
    const [left, right] = outputs[0] ?? [];
    if (!left || !right) return true;
    this.#mixer.process(left, right);
    if (++this.#calls % REPORT_EVERY === 0) this.port.postMessage(this.#mixer.report());
    return true;
  }
}

registerProcessor('listening-mixer', ListeningMixer);
