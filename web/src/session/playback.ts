import { createCompanion } from '../../audio/companion';
import { Playback } from '../../audio/playback';
import { TimelineStorage } from '../../audio/storage';
import { download, Downloads } from './downloads';
import type { Sound, SoundListener } from './sound';

/** Plays the engine: the page's `Sound` on top of the Worker and the player. */
export function startPlayback(listener: SoundListener): Sound {
  // Without it, the keys for play and pause do not reach the page in some browsers.
  const companion = createCompanion();
  const playback = new Playback(randomSeed(), {
    onUpdates: (updates) => {
      listener.onUpdates(updates);
    },
    onStart: (opening) => {
      listener.onStart(opening);
    },
    onPrepared: () => {
      listener.onPrepared();
    },
    onNotSaving: (reason) => {
      listener.onNotSaving(reason);
    },
    onStopped: () => {
      companion.pause();
      listener.onStopped();
    },
    onFailure: (reason, report) => {
      const saveReport = async () => (await download(report ? [report] : [])) ?? '';
      listener.onFailure(report ? { reason, saveReport } : { reason });
    },
  });
  return {
    play: () => {
      companion.play().catch((error: unknown) => {
        console.warn('Some media keys may not work', error);
      });
      return playback.play();
    },
    pause: () => {
      companion.pause();
      return playback.pause();
    },
    setVolume: (volume) => {
      playback.setVolume(volume);
    },
    send: (command) => playback.send(command),
    files: new Downloads(playback),
    forget: async (settings) => {
      // Only one at a time can have the storage.
      playback.end();
      await (await TimelineStorage.open()).forget(settings);
    },
    get position() {
      return playback.position;
    },
    get destination() {
      return playback.destination;
    },
    get playedFrames() {
      return playback.playedFrames;
    },
  };
}

function randomSeed(): number {
  return crypto.getRandomValues(new Uint32Array(1))[0] ?? 0;
}
