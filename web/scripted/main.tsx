import { mount } from '../src/mount';
import { ScriptedSound } from './sound';
import { scriptFor } from './states';

/**
 * The page with a session that only exists in this folder, for development and for tests.
 *
 * The part of the address after `#` names the state that it opens in.
 */
let sound: ScriptedSound | undefined;
const { history, arrange } = scriptFor(location.hash.slice(1));
const page = mount((listener) => (sound = new ScriptedSound(listener, history)));
// Its first messages come before this.
setTimeout(() => {
  if (sound) arrange(page, sound);
});

window.addEventListener('hashchange', () => {
  location.reload();
});
