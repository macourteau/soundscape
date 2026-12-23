import type { CSSProperties } from 'react';
import { KEYS, MODES } from '../music';
import { usePage } from '../page';
import type { BassStyle, Mode } from '../../audio/messages';
import { useStore } from '../state/store';
import { inWords } from '../words';
import { useControl } from './hooks';
import { AmountSetting } from './Setting';

interface Props {
  isUsable: boolean;
  /** The place on the stage, where it lies on that. */
  style?: CSSProperties;
  ref?: React.Ref<HTMLElement>;
}

/** Controls for the whole sound that are one step further away. */
export function Extras({ isUsable, style, ref }: Props) {
  return (
    <section
      ref={ref}
      className={`extras ${style ? 'slides' : ''}`}
      aria-label="Rhythm, space and harmony"
      inert={!isUsable}
      style={style}
    >
      <AmountSetting control="pulse" name="Pulse" inWords={inWords.pulse} className="wide-value" />
      <AmountSetting control="reverb" name="Reverb" />
      <AmountSetting control="echo" name="Echo" />
      <KeyChoice />
      <ModeChoice />
      <BassChoice />
    </section>
  );
}

function KeyChoice() {
  const { model } = usePage();
  const key = useControl(({ key }) => key);
  const mayChange = useControl(({ keyMayChange }) => keyMayChange);
  const heard = useStore(model.moment, (moment) => moment?.key);
  const isComing = useStore(model.moment, (moment) => moment?.keyIsComing ?? false);
  return (
    <div>
      <label className="choice">
        Key
        <select
          value={key ?? ''}
          disabled={key === undefined}
          onChange={(event) => {
            model.setControl({ key: Number(event.currentTarget.value) });
          }}
        >
          {KEYS.map((name, index) => (
            <option key={name} value={index}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <OnItsWay from={isComing && heard !== undefined ? KEYS[heard] : undefined} />
      <label className="check">
        <input
          type="checkbox"
          checked={mayChange ?? false}
          disabled={mayChange === undefined}
          onChange={(event) => {
            model.setControl({ keyMayChange: event.currentTarget.checked });
          }}
        />
        Key may change
      </label>
    </div>
  );
}

function ModeChoice() {
  const { model } = usePage();
  const mode = useControl(({ mode }) => mode);
  const mayChange = useControl(({ modeMayChange }) => modeMayChange);
  const heard = useStore(model.moment, (moment) => moment?.mode);
  const isComing = useStore(model.moment, (moment) => moment?.modeIsComing ?? false);
  return (
    <div>
      <label className="choice">
        Mode
        <select
          value={mode ?? ''}
          disabled={mode === undefined}
          onChange={(event) => {
            model.setControl({ mode: event.currentTarget.value as Mode });
          }}
        >
          {MODES.map((name) => (
            <option key={name}>{name}</option>
          ))}
        </select>
      </label>
      <OnItsWay from={isComing ? heard : undefined} />
      <label className="check">
        <input
          type="checkbox"
          checked={mayChange ?? false}
          disabled={mayChange === undefined}
          onChange={(event) => {
            model.setControl({ modeMayChange: event.currentTarget.checked });
          }}
        />
        Mode may change
      </label>
    </div>
  );
}

/**
 * Says that a key or mode is on its way. The harmony gets there one note at a time, within about
 * two minutes. The line is there all the time, so that nothing moves when it is needed.
 */
function OnItsWay({ from }: { from: string | undefined }) {
  return (
    <p className={`coming fades ${from === undefined ? 'away' : ''}`} role="status">
      {from !== undefined && `On its way from ${from}`}
    </p>
  );
}

function BassChoice() {
  const { model } = usePage();
  const style = useControl(({ bassStyle }) => bassStyle);
  return (
    <label className="choice">
      Bass
      <select
        aria-label="Bass style"
        value={style ?? ''}
        disabled={style === undefined}
        onChange={(event) => {
          model.setControl({ bassStyle: event.currentTarget.value as BassStyle });
        }}
      >
        <option value="long">Long notes</option>
        <option value="plucked">Plucked</option>
      </select>
    </label>
  );
}
