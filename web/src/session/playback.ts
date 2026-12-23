import type { Command as SessionCommand } from '../../audio/messages';
import { Playback } from '../../audio/playback';
import type { Sound, SoundListener } from './sound';

/** Plays the engine: the page's `Sound` on top of the Worker and the player. */
export function startPlayback(listener: SoundListener): Sound {
  let playedFrames = 0;
  const playback = new Playback(randomSeed(), {
    onUpdates: (updates) => {
      listener.onUpdates(updates);
    },
    onReport: (report) => {
      playedFrames = report.playedFrames;
    },
    onFailure: (reason) => {
      listener.onFailure(reason);
    },
  });
  return {
    play: () => playback.play(),
    pause: () => playback.pause(),
    setVolume: (volume) => {
      playback.setVolume(volume);
    },
    // The session refuses what it does not know, with a reason.
    send: (command) => playback.send(command as SessionCommand),
    get playedFrames() {
      return playedFrames;
    },
  };
}

function randomSeed(): number {
  return crypto.getRandomValues(new Uint32Array(1))[0] ?? 0;
}
