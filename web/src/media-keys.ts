import type { Page } from './page';
import { SCENES } from './state/own-scenes';

/** Seconds that the key for the previous track goes back. */
const BACK = 30;

/** Lets the media keys and the browser's own media controls work on the page. */
export function followMediaKeys({ model, seeking, adjusting }: Page): void {
  const { mediaSession } = navigator;
  mediaSession.metadata = new MediaMetadata({ title: 'Soundscape' });
  model.playing.subscribe(() => {
    mediaSession.playbackState = model.playing.value ? 'playing' : 'paused';
  });
  const setPlaying = (playing: boolean) => {
    if (model.playing.value !== playing) model.toggle();
  };
  mediaSession.setActionHandler('play', () => {
    setPlaying(true);
  });
  mediaSession.setActionHandler('pause', () => {
    setPlaying(false);
  });
  mediaSession.setActionHandler('previoustrack', () => {
    if (adjusting.isChangingScene) adjusting.cancelSceneChange();
    else seeking.back(BACK);
  });
  mediaSession.setActionHandler('nexttrack', () => {
    const current = SCENES.findIndex((scene) => scene === model.session.value.scene);
    const name = SCENES[(current + 1) % SCENES.length] ?? SCENES[0];
    if (model.extras) adjusting.changeScene({ name });
  });
}
