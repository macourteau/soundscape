import { followLinks } from './links';
import { mount } from './mount';
import { startPlayback } from './session/playback';

followLinks(mount(startPlayback));
