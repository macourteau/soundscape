import { useLayoutEffect, useRef } from 'react';
import type { Palette } from '../timeline/palette';
import { paintPreview, type Preview } from '../timeline/preview';

/** The left side of the panel: what it is about, and the way out. */
export function Question({
  title,
  text,
  leave,
  onLeave,
}: {
  title: string;
  text: string;
  leave: string;
  onLeave: () => void;
}) {
  return (
    <div>
      <h2 id="panel-title">{title}</h2>
      <p>{text}</p>
      <button className="leave" onClick={onLeave}>
        {leave}
      </button>
    </div>
  );
}

/** An answer with a small picture of what it leads to. */
export function Pick({
  title,
  text,
  preview,
  palette,
  onPick,
}: {
  title: string;
  text: string;
  /** Must stay the same object as long as the picture does. */
  preview: Preview | undefined;
  palette: Palette;
  onPick: () => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    if (canvas.current && preview) paintPreview(canvas.current, preview, palette);
  }, [preview, palette]);
  return (
    <button className="pick" onClick={onPick}>
      <canvas ref={canvas} aria-hidden="true" />
      <b>{title}</b>
      <small>{text}</small>
    </button>
  );
}
