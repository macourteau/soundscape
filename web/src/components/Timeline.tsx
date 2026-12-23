import {
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
} from 'react';
import { usePage } from '../page';
import { SHORTEST_STRETCH } from '../state/keeping';
import { useStore } from '../state/store';
import type { Layout } from '../timeline/layout';
import type { Palette } from '../timeline/palette';
import { TimelineView } from '../timeline/view';
import { duration } from '../words';
import { useBeat, useHasBegun } from './hooks';
import { Slider } from './Slider';

interface Props {
  layout: Layout;
  palette: Palette;
  isOpen: boolean;
  surface: RefObject<HTMLDivElement | null>;
  /** The names and controls of the elements, which lie on the same stage. */
  children: ReactNode;
}

/** Seconds that a key moves the cursor by. */
const STEPS: Partial<Record<string, number>> = {
  ArrowLeft: -10,
  ArrowDown: -10,
  ArrowRight: 10,
  ArrowUp: 10,
  PageDown: -60,
  PageUp: 60,
  Home: -Infinity,
  End: Infinity,
};

/** The pointer selects a stretch once it has moved this far, in pixels. */
const DRAG = 6;

/** The last hour as a picture that is also the way back to any moment of it. */
export function Timeline({ layout, palette, isOpen, surface, children }: Props) {
  const page = usePage();
  const { model, seeking, keeping } = page;
  const hasBegun = useHasBegun();
  const view = useRef<TimelineView>(undefined);
  const stage = useRef<HTMLElement>(null);
  const sounds = useRef<HTMLCanvasElement>(null);
  const guess = useRef<HTMLCanvasElement>(null);
  const field = useRef<HTMLDivElement>(null);
  const invitation = useRef<HTMLDivElement>(null);
  const tip = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; time: number; isSelecting: boolean }>(undefined);

  // The view outlives changes of layout and colours. The effects below pass those on.
  const first = useRef({ layout, palette });
  useLayoutEffect(() => {
    const parts = {
      stage: present(stage),
      sounds: present(sounds),
      guess: present(guess),
      field: present(field),
      invitation: present(invitation),
      surface: present(surface),
      tip: present(tip),
    };
    const created = new TimelineView(parts, page, first.current.layout, first.current.palette);
    view.current = created;
    return () => {
      created.destroy();
    };
  }, [page, surface]);
  useLayoutEffect(() => {
    view.current?.setLayout(layout);
  }, [layout]);
  useLayoutEffect(() => {
    view.current?.setPalette(palette);
  }, [palette]);
  useEffect(() => {
    view.current?.setOpen(isOpen);
  }, [isOpen]);

  const point = (seconds: number | undefined) => {
    view.current?.setCursor(seconds);
  };

  const onPointerMove = (event: ReactPointerEvent) => {
    const timeline = view.current;
    if (!timeline || !hasBegun) return;
    const time = timeline.timeAt(event.clientX);
    const held = event.buttons === 0 ? undefined : drag.current;
    if (!held) {
      if (event.pointerType !== 'touch') point(time);
      return;
    }
    if (!model.extras || (!held.isSelecting && Math.abs(event.clientX - held.x) <= DRAG)) return;
    held.isSelecting = true;
    point(undefined);
    keeping.stretch.set({ from: Math.min(held.time, time), to: Math.max(held.time, time) });
  };

  const onPointerUp = () => {
    const stretch = keeping.stretch.value;
    if (!drag.current?.isSelecting || !stretch) return;
    drag.current = undefined;
    if (stretch.to - stretch.from < SHORTEST_STRETCH) keeping.stretch.set(undefined);
  };

  // A tap waits for its click, or that would land on the question that opens under the finger.
  const onClick = (event: React.MouseEvent) => {
    const held = drag.current;
    drag.current = undefined;
    if (!hasBegun) {
      model.toggle();
      return;
    }
    if (!held || held.isSelecting) return;
    event.stopPropagation();
    point(undefined);
    seeking.to(held.time);
  };

  const onKeyDown = (event: ReactKeyboardEvent) => {
    const timeline = view.current;
    if (!timeline) return;
    const step = STEPS[event.key];
    const isChosen = event.key === 'Enter' || event.key === ' ';
    if (!hasBegun) {
      if (event.key === 'Enter') model.toggle();
    } else if (step !== undefined) {
      event.preventDefault();
      point(seeking.reachable((timeline.cursor ?? model.position) + step));
    } else if (isChosen && timeline.cursor !== undefined) {
      event.preventDefault();
      event.stopPropagation();
      const target = timeline.cursor;
      point(undefined);
      seeking.to(target);
    } else if (event.key === 'Escape') {
      point(undefined);
    }
  };

  return (
    <section
      ref={stage}
      className={`stage ${hasBegun ? 'begun' : ''}`}
      aria-label="Timeline"
      style={{ height: layout.height }}
    >
      <div ref={field} className="field" />
      <canvas ref={guess} className="guess" aria-hidden="true" />
      <canvas ref={sounds} aria-hidden="true" />
      <div
        ref={surface}
        className="surface"
        tabIndex={0}
        role="slider"
        aria-label="Timeline of the last hour. Arrow keys choose a moment, Enter plays from it"
        aria-valuemin={0}
        aria-valuenow={0}
        aria-valuetext={hasBegun ? 'Now' : 'Not started. Enter plays'}
        onPointerDown={(event) => {
          if (event.button !== 0 || !hasBegun || !view.current) return;
          const time = view.current.timeAt(event.clientX);
          drag.current = { x: event.clientX, time, isSelecting: false };
          event.currentTarget.setPointerCapture(event.pointerId);
        }}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerLeave={() => {
          if (!drag.current) point(undefined);
        }}
        onPointerCancel={() => {
          drag.current = undefined;
        }}
        onClick={onClick}
        onKeyDown={onKeyDown}
        onFocus={() => {
          view.current?.announce(model.position);
        }}
        onBlur={() => {
          point(undefined);
        }}
      />
      <StretchPicker view={view} top={layout.height - 40} />
      <div ref={invitation} className="invitation">
        <h2>Press play to begin</h2>
        <p>
          The faint shapes are a guess at the first 20 minutes. Choose a scene or move a slider, and
          they follow.
        </p>
      </div>
      <div ref={tip} className="tip fades away" />
      {children}
    </section>
  );
}

/** Two thumbs on the line of times, which hold the ends of the stretch to save. */
function StretchPicker({ view, top }: { view: RefObject<TimelineView | undefined>; top: number }) {
  const { keeping } = usePage();
  const stretch = useStore(keeping.stretch, (stretch) => stretch);
  return (
    <div className={`stretch fades ${stretch ? '' : 'away'}`} style={{ top }}>
      {stretch && <StretchSlider view={view} from={stretch.from} to={stretch.to} />}
    </div>
  );
}

function StretchSlider({
  view,
  from,
  to,
}: {
  view: RefObject<TimelineView | undefined>;
  from: number;
  to: number;
}) {
  const { model, keeping, seeking } = usePage();
  // The moments move along the page while time goes on.
  useBeat();
  const scale = {
    place: (seconds: number) => view.current?.placeOf(seconds) ?? 0,
    value: (place: number) => view.current?.timeOf(place) ?? 0,
  };
  return (
    <Slider
      label="Stretch to save"
      values={[from, to]}
      min={Math.floor(seeking.reachable(0))}
      max={Math.ceil(seeking.reachable(Infinity))}
      step={1}
      margin={0}
      scale={scale}
      describe={(seconds) => `${duration(model.position - seconds)} ago`}
      onChange={([from, to = from]) => {
        keeping.stretch.set({ from, to });
      }}
    />
  );
}

function present<T>(ref: RefObject<T | null>): T {
  if (!ref.current) throw new Error('a part of the timeline is missing');
  return ref.current;
}
