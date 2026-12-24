import { useRef } from 'react';
import { usePage } from '../page';
import { SAMPLE_RATE } from '../session/sound';
import { middle, rangeAround } from '../state/controls';
import { useStore } from '../state/store';
import type { Room } from '../timeline/layout';
import { clock, inWords, outOf100 } from '../words';
import { Volume } from './Header';
import { useBeat, useControl, useHasBegun, useIsPlaying } from './hooks';
import { MessageSlot } from './MessageSlot';
import { AmountSetting, Setting } from './Setting';

interface Props {
  room: Room;
  isOpen: boolean;
  isInert: boolean;
  onOpen: (isOpen: boolean) => void;
  /** Goes to the controls further down the page. */
  onDown: () => void;
}

/** The slowest and fastest beat that the engine plays, a minute. */
const TEMPO = { min: 30, max: 120 };

/** The controls of the first view, below the timeline. */
export function Controls({ room, isOpen, isInert, onOpen, onDown }: Props) {
  const page = usePage();
  const { model, seeking, adjusting, said, kept } = page;
  const hasBegun = useHasBegun();
  const canAsk = hasBegun && model.extras !== undefined;
  const canReturn = useStore(model.session, ({ offer }) => offer !== undefined);
  const lessButton = useRef<HTMLButtonElement>(null);
  const recordButton = useRef<HTMLButtonElement>(null);
  const { isSaidCovered, isKeptCovered } = useCovering(room);

  const keptSlot = (
    <MessageSlot place={kept} className="kept" fallback={recordButton} isCovered={isKeptCovered} />
  );
  return (
    <section className="controls" aria-label="Controls" inert={isInert}>
      <div className="upper">
        <div className="back" role="group" aria-label="Go back">
          <span className="lead">Go back</span>
          {[
            { seconds: 30, name: '30 s', label: 'Back 30 seconds' },
            { seconds: 60, name: '1 min', label: 'Back 1 minute' },
            { seconds: 300, name: '5 min', label: 'Back 5 minutes' },
          ].map(({ seconds, name, label }) => (
            <button
              key={seconds}
              className="tint"
              aria-label={label}
              disabled={!hasBegun}
              onClick={() => {
                seeking.back(seconds);
              }}
            >
              {name}
            </button>
          ))}
          {room === 'narrow' && <RecordButton ref={recordButton} />}
        </div>
        {room !== 'narrow' && <RecordButton ref={recordButton} />}
        {room === 'wide' && keptSlot}
      </div>
      <div className="upper-right">
        <SaveButton />
        <button
          className="tint"
          aria-expanded={isOpen}
          onClick={() => {
            onOpen(!isOpen);
          }}
        >
          {isOpen ? 'Fewer controls' : 'More controls'}
        </button>
      </div>
      {room !== 'wide' && (
        <button
          className="down"
          aria-label="Key, reverb, echo, pulse, mode and bass style, further down the page"
          onClick={onDown}
        >
          Key, reverb, echo{' '}
          <svg viewBox="0 0 10 14" aria-hidden="true">
            <path d="M5 1V12M1 8L5 12.5L9 8" />
          </svg>
        </button>
      )}
      <div className="settings">
        <AmountSetting control="brightness" name="Brightness" inWords={inWords.brightness} />
        <Tempo />
        <AmountSetting control="eventfulness" name="Eventfulness" inWords={inWords.eventfulness} />
        <Noise />
        <Temperature />
        {room !== 'wide' && <Volume />}
      </div>
      <div className="lower">
        <button
          ref={lessButton}
          className="tint less"
          disabled={!hasBegun}
          onClick={() => {
            adjusting.less();
          }}
        >
          Less of that
        </button>
        {room !== 'wide' && keptSlot}
        <MessageSlot place={said} className="said" fallback={lessButton} isCovered={isSaidCovered} />
        <button
          className={`tint fades home ${canReturn ? '' : 'away'}`}
          onClick={() => {
            seeking.goHome();
          }}
        >
          Return to where I was
        </button>
      </div>
      <div className="lower-right">
        <button
          className="tint stay"
          disabled={!canAsk}
          onClick={() => {
            adjusting.stayLikeThis();
          }}
        >
          Stay like this
        </button>
        <button
          className="tint move"
          disabled={!canAsk}
          onClick={() => {
            adjusting.moveOn();
          }}
        >
          Move on
        </button>
      </div>
    </section>
  );
}

/** On smaller pages both messages share one place, and the latest one covers the other. */
function useCovering(room: Room) {
  const { said, kept } = usePage();
  const saidId = useStore(said.current, (notice) => (notice && !notice.isOver ? notice.id : 0));
  const keptId = useStore(kept.current, (notice) => (notice && !notice.isOver ? notice.id : 0));
  const isShared = room !== 'wide';
  return { isSaidCovered: isShared && keptId > saidId, isKeptCovered: isShared && saidId > keptId };
}

/** Offers a stretch to be saved. While that goes on, it shows how far it is, and cancels it. */
function SaveButton() {
  const { keeping } = usePage();
  const hasBegun = useHasBegun();
  const saving = useStore(keeping.saving, (percent) => percent);
  return (
    <button
      className="tint"
      disabled={!hasBegun}
      onClick={() => {
        if (saving === undefined) keeping.selectRecent();
        else keeping.cancelSaving();
      }}
    >
      {saving === undefined ? 'Save a stretch' : `Cancel, ${saving}%`}
    </button>
  );
}

function RecordButton({ ref }: { ref: React.Ref<HTMLButtonElement> }) {
  const { model, keeping } = usePage();
  const isReady = useStore(model.session, ({ controls }) => controls !== undefined);
  const isRunning = useStore(keeping.recording, (recording) => recording?.isRunning ?? false);
  return (
    <button
      ref={ref}
      className={`tint record ${isRunning ? 'solid' : ''}`}
      disabled={!isReady}
      onClick={() => {
        keeping.toggleRecording();
      }}
    >
      <span className="dot" />
      <span className="text">{isRunning ? <RecordedTime /> : 'Record'}</span>
    </button>
  );
}

function RecordedTime() {
  const { keeping } = usePage();
  useBeat();
  return `Stop ${clock(keeping.recorded)}`;
}

function Tempo() {
  const { model } = usePage();
  const isPlaying = useIsPlaying();
  const tempo = useControl(({ tempo }) => tempo / 1000);
  return (
    <Setting
      name="Tempo"
      label="Tempo"
      className="tempo"
      shown={tempo === undefined ? '' : inWords.tempo(tempo)}
      values={tempo === undefined ? undefined : [tempo]}
      {...TEMPO}
      step={1}
      describe={inWords.tempo}
      sounding={() => (isPlaying ? tempo : undefined)}
      onChange={([tempo]) => {
        model.setControl({ tempo: Math.round(tempo * 1000) });
      }}
    />
  );
}

/** The noise from off to strong. How far it wanders stays the same wherever there is room. */
function Noise() {
  const { model } = usePage();
  const isPlaying = useIsPlaying();
  const range = useControl(({ level }) => level.noise);
  const width = useRef(0);
  const set = useRef<typeof range>(undefined);
  const level = range && middle(range);
  return (
    <Setting
      name="Noise"
      label="Noise"
      shown={level === undefined ? '' : inWords.noise(level)}
      values={level === undefined ? undefined : [level]}
      describe={(value) => `${inWords.noise(value)}, ${outOf100(value)}`}
      sounding={() => (isPlaying ? model.drawn.levels('noise', model.position) : undefined)}
      onChange={([level]) => {
        if (!range) return;
        const isOwn = range.low === set.current?.low && range.high === set.current.high;
        if (!isOwn) width.current = (range.high - range.low) / 1000;
        set.current = rangeAround(level, width.current);
        model.setControl({ level: { element: 'noise', range: set.current } });
      }}
    />
  );
}

/** Works like a thermostat: it shows the value that was set and the current one. */
function Temperature() {
  const { model } = usePage();
  const isPlaying = useIsPlaying();
  const set = useControl(({ temperature }) => temperature / 1000);
  const current = useStore(model.session, ({ temperature }) => temperature);
  const now = isPlaying ? current && current.now / 1000 : undefined;
  const hundredths = (value: number) => Math.round(value * 100);
  return (
    <Setting
      name="Temperature"
      label="Temperature, how much the harmony and instruments change"
      className="temperature"
      shown={
        set === undefined
          ? ''
          : `set ${hundredths(set)}${now === undefined ? '' : `, now ${hundredths(now)}`}${isPlaying ? held(current?.holdsUntil, model.position) : ''}`
      }
      values={set === undefined ? undefined : [set]}
      describe={(value) =>
        `set to ${hundredths(value)}${now === undefined ? '' : `, now ${hundredths(now)}`}`
      }
      sounding={() => now}
      onChange={([value]) => {
        model.setControl({ temperature: Math.round(value * 1000) });
      }}
    />
  );
}

/** How long "Stay like this" goes on holding. */
function held(until: number | undefined, position: number): string {
  const seconds = (until ?? 0) / SAMPLE_RATE - position;
  return seconds > 0 ? `, ${Math.ceil(seconds / 60)} min left` : '';
}
