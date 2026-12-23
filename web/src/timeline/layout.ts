import type { SoundElement } from '../../audio/messages';

/** How much room the page has. The style sheet uses the same limits. */
export type Room = 'narrow' | 'middle' | 'wide';

/** The rows from top to bottom, high sounds to low ones, with the share of spare height they get. */
export const ROWS: readonly { element: SoundElement; share: number }[] = [
  { element: 'leads', share: 42 },
  { element: 'bells', share: 44 },
  { element: 'pads', share: 74 },
  { element: 'tunedNoise', share: 32 },
  { element: 'drone', share: 42 },
  { element: 'bass', share: 36 },
  { element: 'percussion', share: 22 },
  { element: 'noise', share: 36 },
];

/** Height above the rows, for the names of the chords. */
export const TOP = 24;
/** Height below the rows, for the changes and the time. */
export const FOOT = 48;

/** The pads show the most, so their row is never as low as the others. */
const PADS_EXTRA = 18;

export interface Row {
  top: number;
  height: number;
  middle: number;
}

export type Rows = Record<SoundElement, Row>;

/** Places of what moves sideways when the controls open. */
interface Sideways {
  /** Where the present is. */
  present: number;
  names: number;
}

/** Where everything on the timeline is. Heights do not depend on whether the controls are open. */
export interface Layout {
  room: Room;
  width: number;
  height: number;
  rows: Rows;
  closed: Sideways;
  open: Sideways;
  /** Left edges and widths of the controls while they are open. */
  sliders: { left: number; width: number };
  instruments: number;
  wanders: number;
  /** The column of controls for the whole sound. Only on a wide page. */
  extras: { left: number; width: number };
}

export function layOut(room: Room, width: number, windowHeight: number): Layout {
  const least = { narrow: 44, middle: 40, wide: 46 }[room];
  const lowest = TOP + FOOT + least * ROWS.length + PADS_EXTRA;
  const below = { narrow: Infinity, middle: 376, wide: 288 }[room];
  const height = Math.max(lowest, windowHeight - below);
  const rows = divide(height, least);

  if (room === 'narrow') {
    const wanders = width - 8 - 48;
    const left = wanders - 168;
    return {
      ...{ room, width, height, rows, wanders },
      sliders: { left, width: 166 },
      instruments: left - 108,
      closed: { present: width - 122, names: width - 96 },
      open: { present: left - 118, names: left - 108 },
      extras: { left: 0, width: 0 },
    };
  }

  const wide = room === 'wide';
  const right = width - (wide ? (width >= 1480 ? 48 : 32) : 20);
  const extras = wide ? clamp(width * 0.15, 186, 236) : 0;
  const wanders = right - (wide ? extras + 32 : 0) - 82;
  const instruments = wanders - (wide ? 138 : 126);
  const slider = clamp(width * (wide ? 0.14 : 0.17), 120, 270);
  const left = instruments - slider - 8;
  return {
    ...{ room, width, height, rows, wanders, instruments },
    sliders: { left, width: slider },
    closed: { present: right - 100 - (wide ? 62 : 44), names: right - 100 },
    open: { present: left - (wide ? 132 : 122), names: left - 98 },
    extras: { left: right - extras, width: extras },
  };
}

/** Every row is tall enough for its controls. What is left over goes to those that show the most. */
function divide(height: number, least: number): Rows {
  const minimum = ({ element }: { element: SoundElement }) =>
    element === 'pads' ? least + PADS_EXTRA : least;
  const taken = ROWS.reduce((sum, row) => sum + minimum(row), TOP + FOOT);
  const shares = ROWS.reduce((sum, { share }) => sum + share, 0);
  let top = TOP;
  const rows = ROWS.map((row): [SoundElement, Row] => {
    const rowHeight = minimum(row) + ((height - taken) * row.share) / shares;
    const placed = { top, height: rowHeight, middle: top + rowHeight / 2 };
    top += rowHeight;
    return [row.element, placed];
  });
  return Object.fromEntries(rows) as Rows;
}

export function clamp(value: number, low: number, high: number): number {
  return Math.min(Math.max(value, low), high);
}
