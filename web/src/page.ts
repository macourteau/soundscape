import { createContext, use } from 'react';
import type { StartSound } from './session/sound';
import { Adjusting } from './state/adjusting';
import { Heartbeat } from './state/heartbeat';
import { Keeping } from './state/keeping';
import { type Notice, NoticePlace } from './state/notices';
import { OwnScenes } from './state/own-scenes';
import { Seeking } from './state/seeking';
import { SoundModel } from './state/sound-model';

/** Milliseconds until the page says that the sound is being prepared. It usually takes less. */
export const PREPARING_SHOWS_AFTER = 400;

/** Everything behind the page. It lives as long as the page does. */
export interface Page {
  model: SoundModel;
  seeking: Seeking;
  adjusting: Adjusting;
  keeping: Keeping;
  ownScenes: OwnScenes;
  heartbeat: Heartbeat;
  /** The two places for messages: about the sound, and about recordings and files. */
  said: NoticePlace;
  kept: NoticePlace;
}

export function createPage(start: StartSound): Page {
  const model = new SoundModel(start);
  const [said, kept] = [new NoticePlace(), new NoticePlace()];
  const heartbeat = new Heartbeat(() => model.playing.value);
  heartbeat.onBeat(() => {
    model.catchUp();
  });
  model.playing.subscribe(() => {
    heartbeat.beat();
  });
  const sayGoingOn = () => {
    said.say('Going on from where your last visit ended.');
  };
  model.opening.subscribe(() => {
    const { value: opening } = model.opening;
    if (opening === 'continued') sayGoingOn();
    if (opening === 'settingsKept') {
      said.say('The saved timeline could not go on, so a new one begins with your settings.');
    }
  });
  let preparing: Notice | undefined;
  let waiting: ReturnType<typeof setTimeout> | undefined;
  const followPreparing = () => {
    clearTimeout(waiting);
    const isSaid = preparing !== undefined && said.current.value === preparing;
    if (!model.isPreparing.value) {
      if (isSaid) sayGoingOn();
    } else if (model.playing.value && !isSaid) {
      waiting = setTimeout(() => {
        said.say('Preparing the sound, to go on from where your last visit ended.', [], true);
        preparing = said.current.value;
      }, PREPARING_SHOWS_AFTER);
    }
  };
  model.playing.subscribe(followPreparing);
  model.isPreparing.subscribe(followPreparing);
  model.notSaving.subscribe(() => {
    const reason = model.notSaving.value;
    said.say(
      `This timeline is not saved, so it lasts until you close the page: ${reason}.`,
      [],
      true,
    );
  });
  let stopped: Notice | undefined;
  model.isStopped.subscribe(() => {
    if (model.isStopped.value) {
      said.say('The audio device stopped the sound. Press play to continue.', [], true);
      stopped = said.current.value;
    } else if (said.current.value === stopped) said.clear();
  });
  model.failure.subscribe(() => {
    const reload = {
      label: 'Reload',
      run: () => {
        location.reload();
      },
    };
    said.say('The sound has stopped working.', [reload], true);
  });
  return {
    ...{ model, said, kept, heartbeat },
    seeking: new Seeking(model, said),
    adjusting: new Adjusting(model, said),
    keeping: new Keeping(model, kept),
    ownScenes: new OwnScenes(),
  };
}

export const PageContext = createContext<Page | undefined>(undefined);

export function usePage(): Page {
  const page = use(PageContext);
  if (!page) throw new Error('there is no page around this component');
  return page;
}
