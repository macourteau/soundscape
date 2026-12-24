import type { Page } from './page';
import { sceneFrom } from './state/scene-link';

/**
 * Goes to the scene in the page's address, once the session is ready, and also when a link is
 * pasted into a tab that shows the page already. The scene is then taken out of the address, so
 * that a reload does not go to it again. Anything else there is left alone.
 */
export function followLinks({ model, adjusting, said }: Page): void {
  const open = () => {
    const isReady = model.opening.value && model.session.value.controls;
    const scene = isReady && sceneFrom(location.hash);
    // After a failure the scene stays in the address for the reload.
    if (!scene || model.failure.value) return;
    history.replaceState(history.state, '', location.pathname + location.search);
    console.debug('Opening the scene in the address');
    adjusting.changeScene(scene);
    if (!model.hasBegun.value) said.say('The shared scene is loaded.');
  };
  // By then the session has told what the controls are.
  model.opening.subscribe(open);
  window.addEventListener('hashchange', open);
}
