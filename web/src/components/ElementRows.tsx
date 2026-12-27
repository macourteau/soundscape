import { useState } from 'react';
import { instrumentName, instrumentsOf } from '../music';
import { usePage } from '../page';
import type { InstrumentId, LevelRange, SoundElement } from '../../audio/messages';
import { middle, rangeAround } from '../state/controls';
import { useStore } from '../state/store';
import { type Layout, ROWS } from '../timeline/layout';
import { capital, ELEMENT_NAMES, outOf100 } from '../words';
import { useControl, useIsPlaying } from './hooks';
import { Slider } from './Slider';

/** How far a level wanders once that is switched on, from 0 to 1. */
const WANDERS = 0.24;

/** The value of the choice that leaves the instrument to the engine. */
const ANY = 'any';

interface Props {
  layout: Layout;
  /** Whether the controls are open. Only then can they be reached. */
  isOpen: boolean;
}

/** The name of every element level with its row, and its controls on the same line. */
export function ElementRows({ layout, isOpen }: Props) {
  return (
    <div role="group" aria-label="Sounds">
      <span
        className="wanders-title slides"
        aria-hidden="true"
        style={{ left: layout.wanders - 6 }}
      >
        Wanders
      </span>
      {ROWS.map(({ element }) => (
        <ElementRow key={element} element={element} layout={layout} isOpen={isOpen} />
      ))}
    </div>
  );
}

function ElementRow({ element, layout, isOpen }: Props & { element: SoundElement }) {
  const { model } = usePage();
  const isPlaying = useIsPlaying();
  const range = useControl(({ level }) => level[element]);
  const allowed = useControl(({ instruments }) => instruments[element]);
  const current = useStore(model.moment, (moment) => moment?.instruments[element]);
  // A range whose ends meet stays a range, with both thumbs, until "Wanders" is switched off or
  // something else sets the level.
  const [shutAt, setShutAt] = useState<number>();
  const wanders = range !== undefined && (range.high > range.low || range.low === shutAt);

  const name = capital(ELEMENT_NAMES[element]);
  const instruments = instrumentsOf(element);
  const canChoose = instruments.length > 1 && allowed !== undefined;
  const isOff = range?.high === 0;
  const top = layout.rows[element].middle;

  const setLevel = (range: LevelRange, wanders: boolean) => {
    setShutAt(wanders && range.low === range.high ? range.low : undefined);
    model.setControl({ level: { element, range } });
  };
  return (
    <>
      <div className={`element ${canChoose ? 'has-choice' : ''}`} style={{ top }}>
        <b>{name}</b>
        <i>{isOff ? 'Off' : current && instrumentName(current)}</i>
      </div>
      <div
        className="row slides"
        style={{ top, left: layout.sliders.left, width: layout.sliders.width }}
        inert={!isOpen}
      >
        <Slider
          label={`${name} level`}
          values={range && (wanders ? [range.low / 1000, range.high / 1000] : [middle(range)])}
          describe={outOf100}
          sounding={() => (isPlaying ? model.drawn.levels(element, model.position) : undefined)}
          onChange={([low, high = low]) => {
            const range = { low: Math.round(low * 1000), high: Math.round(high * 1000) };
            setLevel(range, wanders);
          }}
        />
      </div>
      {canChoose && (
        <select
          className="instrument slides"
          style={{ top, left: layout.instruments }}
          inert={!isOpen}
          aria-label={`${name} instrument`}
          value={allowed.length === 1 ? allowed[0] : ANY}
          onChange={(event) => {
            const { value } = event.currentTarget;
            const allowed = value === ANY ? instruments : [value as InstrumentId];
            model.setControl({ instruments: { element, allowed } });
          }}
        >
          <option value={ANY}>May change</option>
          {instruments.map((instrument) => (
            <option key={instrument} value={instrument}>
              {instrumentName(instrument)}
            </option>
          ))}
        </select>
      )}
      <label className="check slides" style={{ top, left: layout.wanders }} inert={!isOpen}>
        <input
          type="checkbox"
          aria-label={`${name} wanders within a range`}
          checked={wanders}
          disabled={!range}
          onChange={(event) => {
            if (!range) return;
            const { checked } = event.currentTarget;
            setLevel(rangeAround(middle(range), checked ? WANDERS : 0), checked);
          }}
        />
        <span>Wanders</span>
      </label>
    </>
  );
}
