import type { ControlChange } from '../../audio/messages';
import { readStored, store } from '../storage';
import { Store } from './store';

/** The scenes that the engine has. */
export const SCENES = ['Everyday', 'Still', 'Pulse', 'Glass', 'Deep', 'Cover'] as const;

/** A scene that the listener saved. */
export interface OwnScene {
  name: string;
  controls: ControlChange[];
}

const NAME = 'scenes';

/** The scenes that the listener saved, in this browser. */
export class OwnScenes {
  readonly list = new Store<readonly OwnScene[]>(readStored(NAME, isSceneList) ?? []);

  /** Whether a scene of this name exists, in any case of letters. */
  has(name: string): boolean {
    return [...SCENES, ...this.list.value.map((scene) => scene.name)].some(isSame(name));
  }

  /** Returns whether the browser kept it. */
  save(scene: OwnScene): boolean {
    this.list.update((scenes) => [...scenes, scene]);
    return store(NAME, this.list.value);
  }

  remove(names: ReadonlySet<string>): void {
    this.list.update((scenes) => scenes.filter(({ name }) => !names.has(name)));
    store(NAME, this.list.value);
  }

  /** A name that is free. */
  suggestion(): string {
    let number = 1;
    while (this.has(`My scene ${number}`)) number++;
    return `My scene ${number}`;
  }
}

function isSame(name: string): (other: string) => boolean {
  return (other) => other.toLowerCase() === name.toLowerCase();
}

function isSceneList(value: unknown): value is OwnScene[] {
  return (
    Array.isArray(value) &&
    value.every((scene: Partial<OwnScene> | null) => {
      return typeof scene?.name === 'string' && Array.isArray(scene.controls);
    })
  );
}
