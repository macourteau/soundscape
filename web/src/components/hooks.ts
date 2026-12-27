import { useEffect, useState } from 'react';
import { usePage } from '../page';
import type { Controls } from '../state/controls';
import { useStore } from '../state/store';
import type { Room } from '../timeline/layout';

const NARROW = matchMedia('(max-width: 719px)');
const WIDE = matchMedia('(min-width: 1120px)');

/** How much room the page has. */
export function useRoom(): Room {
  const [room, setRoom] = useState(currentRoom);
  useEffect(() => {
    const update = () => {
      setRoom(currentRoom());
    };
    NARROW.addEventListener('change', update);
    WIDE.addEventListener('change', update);
    return () => {
      NARROW.removeEventListener('change', update);
      WIDE.removeEventListener('change', update);
    };
  }, []);
  return room;
}

function currentRoom(): Room {
  return NARROW.matches ? 'narrow' : WIDE.matches ? 'wide' : 'middle';
}

/** One control. Undefined until the session has started. */
export function useControl<T>(select: (controls: Controls) => T): T | undefined {
  const { model } = usePage();
  return useStore(model.session, ({ controls }) => controls && select(controls));
}

export function useIsPlaying(): boolean {
  const { model } = usePage();
  return useStore(model.playing, (playing) => playing);
}

export function useHasBegun(): boolean {
  const { model } = usePage();
  return useStore(model.hasBegun, (hasBegun) => hasBegun);
}

/** Renders the component again on every beat of the page. Only for what is small and short-lived. */
export function useBeat(): void {
  const { heartbeat } = usePage();
  const [, count] = useState(0);
  useEffect(
    () =>
      heartbeat.onBeat(() => {
        count((beats) => beats + 1);
      }),
    [heartbeat],
  );
}

/** The value, or the last one while there is none, for what fades out with its text. */
export function useLast<T>(value: T | undefined): T | undefined {
  const [last, setLast] = useState(value);
  if (value !== undefined && value !== last) setLast(value);
  return value ?? last;
}
