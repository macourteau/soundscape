import { type RefObject, useEffect, useEffectEvent, useLayoutEffect, useRef } from 'react';
import type { NoticePlace } from '../state/notices';
import { useStore } from '../state/store';

/** Milliseconds that a message stays, without and with something to press. */
const SHORT = 7000;
const LONG = 25_000;

interface Props {
  place: NoticePlace;
  className: string;
  /** Takes the focus when the button that had it is gone. */
  fallback: RefObject<HTMLElement | null>;
  /** Whether another message covers this one. */
  isCovered: boolean;
}

/** A place for messages, with a text and two buttons that never move. */
export function MessageSlot({ place, className, fallback, isCovered }: Props) {
  const notice = useStore(place.current, (notice) => notice);
  const root = useRef<HTMLDivElement>(null);
  const buttons = [useRef<HTMLButtonElement>(null), useRef<HTMLButtonElement>(null)] as const;
  const isShown = notice !== undefined && !notice.isOver;

  useEffect(() => {
    if (!notice || notice.isOver || notice.stays) return;
    let timer: ReturnType<typeof setTimeout>;
    const leave = () => {
      // Whoever is about to press a button gets more time.
      if (root.current?.contains(document.activeElement)) timer = setTimeout(leave, SHORT);
      else place.clear();
    };
    timer = setTimeout(leave, notice.actions.some(Boolean) ? LONG : SHORT);
    return () => {
      clearTimeout(timer);
    };
  }, [notice, place]);

  const keepFocus = useEffectEvent(() => {
    const active = document.activeElement;
    const index = buttons.findIndex((button) => button.current === active);
    const actions = isShown ? notice.actions : [];
    if (index < 0 || actions[index]) return;
    const other = actions.findIndex(Boolean);
    const target = other < 0 ? fallback.current : buttons[other]?.current;
    target?.focus({ preventScroll: true });
  });
  useLayoutEffect(() => {
    keepFocus();
  }, [notice]);

  const actions = notice?.actions ?? [];
  const hasActions = actions.some(Boolean);
  const classes = [
    'slot fades',
    className,
    isShown ? '' : 'away',
    hasActions ? '' : 'plain',
    isCovered ? 'covered' : '',
  ];
  return (
    <div ref={root} className={classes.filter(Boolean).join(' ')} role="status">
      <span key={notice?.id}>{notice?.text}</span>
      {buttons.map((ref, index) => {
        const action = actions[index];
        return (
          <button
            key={index}
            ref={ref}
            className={`tint fades ${action ? '' : 'away'}`}
            tabIndex={isShown && action ? 0 : -1}
            onClick={action?.run}
          >
            {action?.label}
          </button>
        );
      })}
    </div>
  );
}
