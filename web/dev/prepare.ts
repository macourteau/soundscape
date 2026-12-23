import { loadEngineBuild } from '../audio/engine-build';
import { TimelineStorage } from '../audio/storage';
import { LiveSession } from '../audio/wasm/soundscape_wasm';
import type { PrepareProgress } from './messages';

declare const self: DedicatedWorkerGlobalScope;

const MINUTES = 3;
const FRAMES_PER_MINUTE = 60 * 48_000;
const CHUNK_FRAMES = 1024;

/** The tempo changes here, so that a seek to an earlier moment has something to ask. */
const CHANGE_AT = 1.5 * FRAMES_PER_MINUTE;

/** Plays a timeline as fast as possible and saves it like live playback does. */
async function prepare(): Promise<void> {
  const build = await loadEngineBuild();
  const storage = await TimelineStorage.open();
  const session = new LiveSession(1, [], true);
  const chunk = new Float32Array(2 * CHUNK_FRAMES);
  let replace = true;
  for (let frame = 0; frame < MINUTES * FRAMES_PER_MINUTE + CHUNK_FRAMES; frame += CHUNK_FRAMES) {
    if (frame <= CHANGE_AT && CHANGE_AT < frame + CHUNK_FRAMES) {
      session.execute({ setControl: { tempo: 90_000 } });
    }
    session.render(chunk);
    session.takeUpdates();
    for (let save; (save = session.takeSave()); ) {
      await storage.write(build, save, replace);
      replace = false;
      report({ minutes: Math.floor(frame / FRAMES_PER_MINUTE), done: false });
    }
  }
  report({ minutes: MINUTES, done: true });
}

function report(progress: PrepareProgress): void {
  self.postMessage(progress);
}

void prepare();
