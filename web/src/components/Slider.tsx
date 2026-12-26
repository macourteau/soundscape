import {
  type PointerEvent as ReactPointerEvent,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from 'react';
import { usePage } from '../page';
import { clamp } from '../timeline/layout';

/** Values of the thumbs: one value, or the two ends of a range. */
export type Values = readonly [number] | readonly [number, number];

interface Props {
  label: string;
  /** Undefined while the value is not known. The slider then has no thumb. */
  values: Values | undefined;
  min?: number;
  max?: number;
  step?: number;
  /** The value in words. */
  describe: (value: number) => string;
  onChange: (values: Values) => void;
  /** What is sounding, from `min` to `max`, or undefined if nothing is. Asked on every beat. */
  sounding?: () => number | undefined;
  /** For a slider that lies on another scale: the place of a value, and the value at a place. */
  scale?: Scale;
  /** Room for half a thumb at both ends, in pixels. */
  margin?: number;
  className?: string;
}

interface Scale {
  place: (value: number) => number;
  value: (place: number) => number;
}

/** What the pointer holds. */
interface Hold {
  pointer: number;
  /** Where it went down. */
  x: number;
  left: number;
  width: number;
  /** The thumb that follows it, and how far off its centre it was taken. */
  thumb?: 0 | 1;
  slip: number;
}

/** The outline from its left tip to where its straight middle begins, in pixels. */
const END = 'M22 .8C14.5 .8 12.3 8 0 8C12.3 8 14.5 15.2 22 15.2';
/** Width of both ends together, in pixels. */
const ENDS = 44;

const SOUNDING = 'M0 8C28 8 33 .8 50 .8S72 8 100 8C72 8 67 15.2 50 15.2S28 8 0 8Z';

/** A finger that moves less than this has not decided between scrolling and sliding. */
const DECISION = 5;

/** A thumb that is taken within this distance of its centre does not jump to the pointer. */
const REACH = 20;

/**
 * The one slider of the page: the outline is the setting, the solid shape is what is sounding.
 *
 * Its size does not depend on its value. While it is held, only the pointer moves it.
 */
export function Slider(props: Props) {
  const { label, min = 0, max = 1, step = 0.01, margin = 16, className = '' } = props;
  const scale = props.scale ?? {
    place: (value: number) => (value - min) / (max - min),
    value: (place: number) => min + place * (max - min),
  };
  const { heartbeat } = usePage();
  const rail = useRef<HTMLSpanElement>(null);
  const active = useRef<SVGSVGElement>(null);
  const inputs = [useRef<HTMLInputElement>(null), useRef<HTMLInputElement>(null)] as const;
  const hold = useRef<Hold | undefined>(undefined);
  const [heldValues, setHeldValues] = useState<Values>();
  const values = heldValues ?? props.values;

  const showSounding = useEffectEvent(() => {
    const element = active.current;
    if (!element) return;
    const value = props.sounding?.();
    element.style.visibility = value === undefined ? 'hidden' : 'visible';
    if (value !== undefined) element.style.left = left(scale.place(value), margin);
  });
  useEffect(() => {
    showSounding();
    return heartbeat.onBeat(showSounding);
  }, [heartbeat]);
  // A setting that has just been changed shows at once, not on the next beat.
  useEffect(showSounding);

  const move = (thumb: 0 | 1, value: number): Values | undefined => {
    if (!values) return undefined;
    const next = withThumb(values, thumb, value);
    props.onChange(next);
    return next;
  };

  const follow = (event: ReactPointerEvent) => {
    const held = hold.current;
    if (held?.thumb === undefined) return;
    const place = (event.clientX - held.left - margin) / (held.width - 2 * margin) - held.slip;
    const value = Math.round(scale.value(clamp(place, 0, 1)) / step) * step;
    const next = move(held.thumb, value);
    if (next) setHeldValues(next);
  };

  const grab = (event: ReactPointerEvent) => {
    const held = hold.current;
    if (!held || !values) return;
    const width = held.width - 2 * margin;
    const place = (held.x - held.left - margin) / width;
    const distances = values.map((value) => scale.place(value) - place);
    const [first = 0, second = Infinity] = distances;
    const isSecond =
      Math.abs(second) < Math.abs(first) || (second === first && first < 0 && values.length > 1);
    held.thumb = isSecond ? 1 : 0;
    const distance = isSecond ? second : first;
    held.slip = Math.abs(distance * width) < REACH ? -distance : 0;
    inputs[held.thumb].current?.focus({ preventScroll: true });
    follow(event);
  };

  const release = (event: ReactPointerEvent) => {
    if (hold.current?.pointer !== event.pointerId) return;
    if (event.type === 'pointerup' && hold.current.thumb === undefined) grab(event);
    hold.current = undefined;
    setHeldValues(undefined);
  };

  const places = values?.map(scale.place) ?? [];
  const [low = 0, high = low] = places;
  return (
    <span
      className={`slider ${className}`}
      onPointerDown={(event) => {
        if (event.button !== 0 || hold.current || !values || !rail.current) return;
        const { left, width } = rail.current.getBoundingClientRect();
        hold.current = { pointer: event.pointerId, x: event.clientX, left, width, slip: 0 };
        event.currentTarget.setPointerCapture(event.pointerId);
        if (event.pointerType === 'touch') return;
        event.preventDefault();
        grab(event);
      }}
      onPointerMove={(event) => {
        const held = hold.current;
        if (held?.pointer !== event.pointerId) return;
        if (held.thumb !== undefined) follow(event);
        else if (Math.abs(event.clientX - held.x) > DECISION) grab(event);
      }}
      onPointerUp={release}
      onPointerCancel={release}
    >
      {(values ?? [0]).map((value, index) => (
        <input
          key={index}
          ref={inputs[index as 0 | 1]}
          type="range"
          disabled={!values}
          aria-label={values?.length === 2 ? `${label}, ${index ? 'highest' : 'lowest'}` : label}
          aria-valuetext={values && props.describe(value)}
          {...{ min, max, step, value }}
          onChange={(event) => {
            move(index as 0 | 1, event.currentTarget.valueAsNumber);
          }}
        />
      ))}
      <span className="rail" ref={rail}>
        {values && (
          <span
            className="setting"
            aria-hidden="true"
            style={{
              left: left((low + high) / 2, margin),
              width: `calc(${high - low} * (100% - ${2 * margin}px) + ${ENDS}px)`,
            }}
          >
            <svg className="middle" viewBox="0 0 1 16" preserveAspectRatio="none">
              <path d="M0 .8H1M0 15.2H1" vectorEffect="non-scaling-stroke" />
            </svg>
            <svg className="end">
              <path d={END} />
            </svg>
            <svg className="end">
              <path d={END} />
            </svg>
          </span>
        )}
        <svg
          ref={active}
          className="sounding"
          viewBox="0 0 100 16"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <path d={SOUNDING} />
        </svg>
      </span>
    </span>
  );
}

/** Moves one thumb. The other one of a range stops it. */
function withThumb(values: Values, thumb: 0 | 1, value: number): Values {
  if (values.length === 1) return [value];
  const [low, high] = values;
  return thumb === 0 ? [Math.min(value, high), high] : [low, Math.max(value, low)];
}

function left(place: number, margin: number): string {
  return `calc(${margin}px + ${clamp(place, 0, 1)} * (100% - ${2 * margin}px))`;
}
