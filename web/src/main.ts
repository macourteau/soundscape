import { Playback } from '../audio/playback';

const button = document.querySelector<HTMLButtonElement>('#play');
const status = document.querySelector('#status');
if (!button || !status) throw new Error('the page is incomplete');

let playback: Playback | undefined;

button.addEventListener('click', () => {
  playback ??= new Playback(randomSeed(), {
    onFailure(reason) {
      status.textContent = `Playback stopped: ${reason}`;
    },
  });
  const change = playback.playing ? playback.pause() : playback.play();
  button.textContent = playback.playing ? 'Pause' : 'Play';
  change.catch((error: unknown) => {
    status.textContent = `Playback did not start: ${String(error)}`;
  });
});

function randomSeed(): number {
  return crypto.getRandomValues(new Uint32Array(1))[0] ?? 0;
}
