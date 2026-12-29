import { useState } from 'react';
import { usePage } from '../page';
import type { SaveManner } from '../../audio/messages';
import { SAMPLE_RATE } from '../session/sound';
import { useStore } from '../state/store';
import type { Palette } from '../timeline/palette';
import type { Preview } from '../timeline/preview';
import { duration } from '../words';
import { useLast } from './hooks';
import { Pick, Question } from './Pick';

const MANNERS: Record<SaveManner, readonly [title: string, text: string]> = {
  asHeard: ['As heard', 'The notes and tails you heard, faded at each end.'],
  finishedPiece: ['As a finished piece', 'Builds up and rings out, so it is longer.'],
};

/** Saves a part of the timeline that was heard already. */
export function SaveStretch({ palette }: { palette: Palette }) {
  const { model, keeping } = usePage();
  const stretch = useLast(useStore(keeping.stretch, (stretch) => stretch));
  const manner = useStore(keeping.manner, (manner) => manner);
  const [drawn] = useState(() => model.drawn);
  const [whole] = useState<Preview>(() => ({
    ...{ score: drawn.score, levels: drawn.levels, manner: 'exact' },
    ...{ from: drawn.start, to: drawn.timeline.end / SAMPLE_RATE },
  }));
  const [previews, setPreviews] = useState<{ audio: Preview; midi: Preview; of: object }>();
  if (stretch && previews?.of !== stretch) {
    const part = { score: drawn.score, levels: drawn.levels, ...stretch };
    setPreviews({
      audio: { ...part, manner: 'exact' },
      midi: { ...part, manner: 'notes' },
      of: stretch,
    });
  }
  if (!stretch) return undefined;
  return (
    <>
      <Question
        title={`Save ${duration(stretch.to - stretch.from)}`}
        text="Drag the two ends on the timeline to change it."
        leave="Cancel"
        onLeave={() => {
          keeping.stretch.set(undefined);
        }}
      />
      <div className="picks four">
        <fieldset className="manners">
          <legend className="hidden">How to save it</legend>
          {(['asHeard', 'finishedPiece'] as const).map((option) => (
            <label key={option}>
              <input
                type="radio"
                name="manner"
                checked={manner === option}
                onChange={() => {
                  keeping.manner.set(option);
                }}
              />
              <span>
                <b>{MANNERS[option][0]}</b>
                <small>{MANNERS[option][1]}</small>
              </span>
            </label>
          ))}
        </fieldset>
        <Pick
          title="Audio"
          text={
            manner === 'asHeard'
              ? 'The sound as you heard it.'
              : 'The sound, with a beginning and an end.'
          }
          preview={previews?.audio}
          palette={palette}
          onPick={() => {
            keeping.save('audio');
          }}
        />
        <Pick
          title="MIDI"
          text="The notes, not the sound. For your own instruments."
          preview={previews?.midi}
          palette={palette}
          onPick={() => {
            keeping.save('midi');
          }}
        />
        <Pick
          title="Replay file"
          text="The whole timeline, as a recipe for the command line."
          preview={whole}
          palette={palette}
          onPick={() => {
            keeping.saveReplay();
          }}
        />
      </div>
    </>
  );
}
