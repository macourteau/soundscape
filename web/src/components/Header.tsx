import { type MouseEvent, useLayoutEffect, useRef } from 'react';
import { usePage } from '../page';
import { SCENES } from '../state/own-scenes';
import { useStore } from '../state/store';
import type { Room } from '../timeline/layout';
import { describeSound, outOf100 } from '../words';
import { useIsPlaying } from './hooks';
import { OwnScenesSheet } from './OwnScenesSheet';
import { Setting } from './Setting';

export function PlayButton() {
  const { model } = usePage();
  const isPlaying = useIsPlaying();
  const hasFailed = useStore(model.failure, (failure) => failure !== undefined);
  return (
    <button
      className={`play ${isPlaying ? 'on' : ''}`}
      aria-label={isPlaying ? 'Pause' : 'Play'}
      disabled={hasFailed}
      onClick={() => {
        model.toggle();
      }}
    >
      <svg className="play-sign" viewBox="0 0 44 44" aria-hidden="true">
        <path d="M12 5C17 9 31 16 39 22C31 28 17 35 12 39C14 30 14 14 12 5Z" />
      </svg>
      <svg className="pause-sign" viewBox="0 0 44 44" aria-hidden="true">
        <path d="M14 5C18 14 18 30 14 39C10 30 10 14 14 5ZM30 5C34 14 34 30 30 39C26 30 26 14 30 5Z" />
      </svg>
    </button>
  );
}

/**
 * Opens or closes the sheet of a button, and lets the listener type into it.
 *
 * The browser would open it as well, but tells the page only some time later. To move the focus then
 * would take it away from where the listener has gone in the meantime.
 */
function toggleSheet(event: MouseEvent<HTMLButtonElement>): void {
  event.preventDefault();
  const sheet = event.currentTarget.popoverTargetElement as HTMLElement;
  if (!sheet.togglePopover() || !matchMedia('(hover: hover)').matches) return;
  const field = sheet.querySelector('input');
  field?.focus();
  field?.select();
}

/** The scenes in a row, with a mark below the one that was chosen last. */
export function Scenes({ room }: { room: Room }) {
  const { model, adjusting, ownScenes } = usePage();
  const current = useStore(model.session, ({ scene }) => scene?.name);
  const own = useStore(ownScenes.list, (list) => list);
  const isReady = useStore(model.session, ({ controls }) => controls !== undefined);
  const isOwn = own.some(({ name }) => name === current);
  const row = useRef<HTMLDivElement>(null);
  const mark = useRef<SVGSVGElement>(null);

  // The mark slides to its button, wherever the page has put that.
  useLayoutEffect(() => {
    const place = () => {
      const button = row.current?.querySelector<HTMLElement>('[aria-pressed=true]');
      if (!mark.current) return;
      mark.current.style.opacity = button ? '1' : '0';
      if (!button) return;
      const middle = button.offsetLeft + button.offsetWidth / 2;
      mark.current.style.transform = `translateX(${middle}px)`;
    };
    place();
    window.addEventListener('resize', place);
    return () => {
      window.removeEventListener('resize', place);
    };
  }, [current, isOwn, room]);

  return (
    <div className="scenes" role="group" aria-label="Scenes" ref={row}>
      {SCENES.map((name) => (
        <button
          key={name}
          aria-pressed={name === current}
          disabled={!isReady}
          onClick={() => {
            adjusting.changeScene({ name });
          }}
        >
          {name}
        </button>
      ))}
      <button
        className="own"
        aria-pressed={isOwn}
        aria-label="Your scenes"
        popoverTarget="own-scenes"
        onClick={toggleSheet}
        disabled={!isReady}
      >
        {room === 'narrow' ? 'Yours' : 'Your scenes'}
      </button>
      <svg ref={mark} className="mark" viewBox="0 0 100 16" preserveAspectRatio="none" aria-hidden>
        <path d="M0 8C28 8 33 .8 50 .8S72 8 100 8C72 8 67 15.2 50 15.2S28 8 0 8Z" />
      </svg>
      <OwnScenesSheet id="own-scenes" anchor={row} />
    </div>
  );
}

/** The sound in plain language. A quiet line that is not a control. */
export function Sentence({ room }: { room: Room }) {
  const { model } = usePage();
  const controls = useStore(model.session, ({ controls }) => controls);
  const moment = useStore(model.moment, (moment) => moment);
  const parts = controls && moment ? describeSound(controls, moment) : [];
  const [first, second, third] = parts;
  const lines =
    room === 'narrow'
      ? parts
      : room === 'wide'
        ? [parts.join(' ')]
        : [[first, second].join(' '), third];
  return (
    <p className="sentence">
      {lines.map((line, index) => (
        <span key={index}>{line} </span>
      ))}
    </p>
  );
}

export function Volume({ className = '' }: { className?: string }) {
  const { model } = usePage();
  const volume = useStore(model.volume, (volume) => volume);
  const isPlaying = useIsPlaying();
  return (
    <Setting
      className={`volume ${className}`}
      name="Volume"
      label="Volume"
      shown={String(Math.round(volume * 100))}
      values={[volume]}
      describe={outOf100}
      sounding={() => (isPlaying ? volume : undefined)}
      onChange={([volume]) => {
        model.setVolume(volume);
      }}
    />
  );
}
