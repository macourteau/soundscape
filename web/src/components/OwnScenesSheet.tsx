import {
  type RefObject,
  type SubmitEvent,
  type ToggleEvent,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import { usePage } from '../page';
import { allChanges } from '../state/controls';
import { linkTo, sceneFrom } from '../state/scene-link';
import { useStore } from '../state/store';
import { clamp } from '../timeline/layout';

const LONGEST_NAME = 14;

/**
 * The listener's own scenes, in a sheet over the page.
 *
 * A scene that is removed keeps its line until the sheet closes, so nothing moves under the pointer
 * and it can come back.
 */
export function OwnScenesSheet({
  id,
  anchor,
}: {
  id: string;
  anchor: RefObject<HTMLElement | null>;
}) {
  const { model, adjusting, ownScenes } = usePage();
  const scenes = useStore(ownScenes.list, (list) => list);
  const current = useStore(model.session, ({ scene }) => scene?.name);
  const [name, setName] = useState('');
  const [note, setNote] = useState('');
  const [removed, setRemoved] = useState<ReadonlySet<string>>(new Set());
  const sheet = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const lastLine = useRef<HTMLLIElement>(null);
  const count = useRef(scenes.length);

  useLayoutEffect(() => {
    if (scenes.length > count.current) lastLine.current?.scrollIntoView({ block: 'nearest' });
    count.current = scenes.length;
  }, [scenes]);

  const save = (event: SubmitEvent) => {
    event.preventDefault();
    const { controls } = model.session.value;
    const wanted = name.trim();
    if (!controls) return;
    if (wanted === '') {
      setNote('Give it a name first.');
      return;
    }
    if (ownScenes.has(wanted) && !removed.has(wanted)) {
      field.current?.select();
      setNote(`${wanted} is taken. Choose another name.`);
      return;
    }
    if (removed.has(wanted)) {
      ownScenes.remove(new Set([wanted]));
      setRemoved(new Set([...removed].filter((other) => other !== wanted)));
    }
    const scene = { name: wanted, controls: allChanges(controls) };
    const isKept = ownScenes.save(scene);
    adjusting.changeScene(scene);
    setName(ownScenes.suggestion());
    setNote(isKept ? `Saved as ${wanted}.` : `${wanted} lasts until you close the page.`);
  };

  const copyLink = async () => {
    const { controls } = model.session.value;
    if (!controls) return;
    try {
      await navigator.clipboard.writeText(linkTo(controls));
      setNote('Link copied.');
    } catch (error) {
      console.warn('Cannot copy the link', error);
      setNote('The browser did not allow copying.');
    }
  };

  const importLink = async () => {
    try {
      const scene = sceneFrom(await navigator.clipboard.readText());
      if (scene) adjusting.changeScene(scene);
      setNote(scene ? 'Scene imported.' : 'There is no scene in the clipboard.');
    } catch (error) {
      console.warn('Cannot read the clipboard', error);
      setNote('The browser did not allow reading the clipboard.');
    }
  };

  const prepare = (event: ToggleEvent<HTMLDivElement>) => {
    if (event.newState !== 'open' || !sheet.current || !anchor.current) return;
    const button = anchor.current.querySelector('.own')?.getBoundingClientRect();
    if (!button) return;
    const { style } = sheet.current;
    const width = Math.min(innerWidth - 16, innerWidth < 720 ? 359 : 460);
    style.left = `${clamp(button.left, 8, innerWidth - width - 8)}px`;
    style.top = `${button.bottom + scrollY + 8}px`;
    setName(ownScenes.suggestion());
    setNote('');
  };

  const settle = (event: ToggleEvent<HTMLDivElement>) => {
    if (event.newState === 'open') {
      if (!matchMedia('(hover: hover)').matches) return;
      field.current?.focus();
      field.current?.select();
    } else if (removed.size > 0) {
      ownScenes.remove(removed);
      setRemoved(new Set());
    }
  };

  const mark = (scene: string, isRemoved: boolean) => {
    const others = [...removed].filter((other) => other !== scene);
    setRemoved(new Set(isRemoved ? [...others, scene] : others));
    setNote(isRemoved ? `${scene} is removed when you close this.` : '');
  };

  return (
    <div
      id={id}
      ref={sheet}
      className="sheet"
      popover="auto"
      role="group"
      aria-label="Your scenes"
      onBeforeToggle={prepare}
      onToggle={settle}
    >
      <form onSubmit={save}>
        <label htmlFor={`${id}-name`}>Save the settings as they are</label>
        <input
          id={`${id}-name`}
          ref={field}
          type="text"
          maxLength={LONGEST_NAME}
          autoComplete="off"
          value={name}
          onChange={(event) => {
            setName(event.currentTarget.value);
          }}
        />
        <button className="solid">Save</button>
      </form>
      <div className="share">
        <button className="tint" onClick={() => void copyLink()}>
          Copy as a link
        </button>
        <button className="tint" onClick={() => void importLink()}>
          Import from clipboard
        </button>
      </div>
      <p className="note" role="status">
        {note}
      </p>
      <ul className="shelf" aria-label="Saved scenes">
        {scenes.map((scene, index) => {
          const isRemoved = removed.has(scene.name);
          return (
            <li key={scene.name} ref={index === scenes.length - 1 ? lastLine : undefined}>
              <button
                title={scene.name}
                aria-pressed={scene.name === current}
                disabled={isRemoved}
                onClick={() => {
                  adjusting.changeScene(scene);
                }}
              >
                {scene.name}
              </button>
              <button
                className="tint"
                aria-label={isRemoved ? `Keep ${scene.name} after all` : `Remove ${scene.name}`}
                onClick={() => {
                  mark(scene.name, !isRemoved);
                }}
              >
                {isRemoved ? 'Undo' : 'Remove'}
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
