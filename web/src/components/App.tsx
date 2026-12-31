import { useEffect, useMemo, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { type Page, PageContext } from '../page';
import { useStore } from '../state/store';
import { readStored, store } from '../storage';
import { type Layout, layOut } from '../timeline/layout';
import { type Palette, readPalette } from '../timeline/palette';
import { Controls } from './Controls';
import { ElementRows } from './ElementRows';
import { Extras } from './Extras';
import { PlayButton, Scenes, Sentence, Volume } from './Header';
import { useRoom } from './hooks';
import { Panel, usePanelKind } from './Panel';
import { Timeline } from './Timeline';

export function App({ page }: { page: Page }) {
  return (
    <PageContext value={page}>
      <Soundscape page={page} />
    </PageContext>
  );
}

function Soundscape({ page }: { page: Page }) {
  const layout = useLayout();
  const { room } = layout;
  const [palette, themeButton] = useTheme();
  const [isOpen, setOpen] = useState(false);
  const surface = useRef<HTMLDivElement>(null);
  const extras = useRef<HTMLElement>(null);
  const panel = usePanelKind();
  const isAsking = panel !== undefined;
  useSpaceBar(page);
  useHarmonyColour(page);

  // On a small page the timeline may be out of view when a question marks a moment on it.
  useEffect(() => {
    if (!isAsking || room === 'wide' || scrollY === 0) return;
    const isCalm = matchMedia('(prefers-reduced-motion: reduce)').matches;
    scrollTo({ top: 0, behavior: isCalm ? 'instant' : 'smooth' });
  }, [isAsking, room]);

  const goDown = () => {
    extras.current?.scrollIntoView();
    extras.current?.querySelector('input')?.focus({ preventScroll: true });
  };
  const extrasPlace = { ...layout.extras, top: 24, height: layout.height - 72 };
  return (
    <div className={isAsking ? 'page asking' : 'page'}>
      <h1 className="hidden">Soundscape</h1>
      <header inert={isAsking}>
        <PlayButton />
        <Scenes room={room} />
        <Sentence room={room} />
        {room === 'wide' && <Volume />}
        {room !== 'narrow' && themeButton}
      </header>
      <main>
        <Timeline layout={layout} palette={palette} isOpen={isOpen} surface={surface}>
          <div className="elements" inert={isAsking}>
            <ElementRows layout={layout} isOpen={isOpen} />
            {room === 'wide' && <Extras isUsable={isOpen} style={extrasPlace} />}
          </div>
        </Timeline>
        <Controls room={room} isOpen={isOpen} isInert={isAsking} onOpen={setOpen} onDown={goDown} />
        {room !== 'wide' && <Extras isUsable={!isAsking} ref={extras} />}
        <footer inert={isAsking && room !== 'narrow'}>
          {room === 'narrow' && themeButton}
          {/* In a tab of its own, as the music would stop if this page went away. */}
          <a href="https://github.com/tonemill-dev/tonemill" target="_blank" rel="noopener">
            powered by Tonemill
          </a>
        </footer>
      </main>
      <Panel kind={panel} palette={palette} fallback={surface} />
    </div>
  );
}

/** Where everything on the timeline is, for the size of the window. */
function useLayout(): Layout {
  const room = useRoom();
  const [size, setSize] = useState(windowSize);
  useEffect(() => {
    const update = () => {
      setSize(windowSize());
    };
    // Scroll bars change the width without a change of the window.
    const observer = new ResizeObserver(update);
    observer.observe(document.documentElement);
    window.addEventListener('resize', update);
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', update);
    };
  }, []);
  const { width, height } = size;
  return useMemo(() => layOut(room, width, height), [room, width, height]);
}

function windowSize(): { width: number; height: number } {
  return { width: document.documentElement.clientWidth, height: innerHeight };
}

type Theme = 'day' | 'night';

/** The page by day or by night: as the system has it, until the listener chooses. */
function useTheme(): [Palette, React.ReactNode] {
  const [{ theme, palette }, setShown] = useState(() => {
    return show(readStored('page', isTheme) ?? systemTheme());
  });

  const change = (next: Theme) => {
    const isCalm = matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (isCalm || !('startViewTransition' in document)) setShown(show(next));
    else {
      document.startViewTransition(() => {
        flushSync(() => {
          setShown(show(next));
        });
      });
    }
  };
  const other = theme === 'night' ? 'day' : 'night';
  const button = (
    <button
      className="theme"
      onClick={() => {
        store('page', other);
        change(other);
      }}
    >
      {other === 'night' ? 'Night page' : 'Day page'}
    </button>
  );
  return [palette, button];
}

/** Puts the document into its colours by day or by night, and reads them for the timeline. */
function show(theme: Theme): { theme: Theme; palette: Palette } {
  document.documentElement.dataset.page = theme;
  return { theme, palette: readPalette() };
}

function systemTheme(): Theme {
  return matchMedia('(prefers-color-scheme: dark)').matches ? 'night' : 'day';
}

function isTheme(value: unknown): value is Theme {
  return value === 'day' || value === 'night';
}

/** The space bar plays and pauses wherever it has no other meaning. */
function useSpaceBar({ model }: Page): void {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const isTaken = (event.target as Element).closest('button, select, input');
      if (event.key !== ' ' || event.defaultPrevented || isTaken || model.failure.value) return;
      event.preventDefault();
      model.toggle();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, [model]);
}

/** Sliders show what is sounding in the colour of the chord. */
function useHarmonyColour({ model }: Page): void {
  const hue = useStore(model.moment, (moment) => moment?.hue ?? 0);
  useEffect(() => {
    document.documentElement.style.setProperty('--hue', `var(--hue-${hue})`);
  }, [hue]);
}
