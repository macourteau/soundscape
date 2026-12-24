import { createCompanion } from '../../audio/companion';
import { Playback } from '../../audio/playback';
import { Downloads } from './downloads';
import type { Sound, SoundListener } from './sound';

/** Plays the engine: the page's `Sound` on top of the Worker and the player. */
export function startPlayback(listener: SoundListener): Sound {
  const playback = new Playback(randomSeed(), {
    onUpdates: (updates) => {
      listener.onUpdates(updates);
    },
    onStart: (opening) => {
      listener.onStart(opening);
    },
    onNotSaving: (reason) => {
      listener.onNotSaving(reason);
    },
    onFailure: (reason) => {
      listener.onFailure(reason);
    },
  });
  // Without it, the keys for play and pause do not reach the page in some browsers.
  const companion = createCompanion();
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
