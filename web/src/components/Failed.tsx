import { useState } from 'react';
import { usePage } from '../page';
import { SAMPLE_RATE } from '../session/sound';
import { useStore } from '../state/store';
import type { Palette } from '../timeline/palette';
import type { Preview } from '../timeline/preview';
import { Pick, Question } from './Pick';

/** How much of the timeline the picture for reloading shows, in seconds. */
const RECENT = 300;

/** The ways to go on after the sound has stopped working. */
export function Failed({ palette }: { palette: Palette }) {
  const { model } = usePage();
  const saveReport = useStore(model.failure, (failure) => failure?.saveReport);
  const isSaved = useStore(model.notSaving, (reason) => reason === undefined);
  const [report, setReport] = useState<string>();
  const [{ recent, notes }] = useState(() => {
    const { score, levels, start, timeline } = model.drawn;
    const end = timeline.end / SAMPLE_RATE;
    if (end <= start) return {};
    const known = { score, levels, to: end };
    const recent: Preview = { ...known, from: Math.max(start, end - RECENT), manner: 'exact' };
    const notes: Preview = { ...known, from: start, manner: 'notes' };
    return { recent, notes };
  });

  const startAnew = () => {
    model
      .forget()
      .catch((error: unknown) => {
        // Then there is nothing that this page has saved.
        console.warn('Cannot forget the saved timeline', error);
      })
      .finally(() => {
        location.reload();
      });
  };
  return (
    <>
      <Question
        title="The sound has stopped working"
        text="Reload first. If it stops again, start a new piece."
      />
      <div className="picks">
        <Pick
          title="Reload"
          text={
            isSaved
              ? 'The timeline goes on from its last saved minute.'
              : 'What was saved of the timeline goes on, or a new one begins.'
          }
          preview={recent}
          palette={palette}
          onPick={() => {
            location.reload();
          }}
        />
        <Pick
          title="Save a report"
          text={
            !saveReport
              ? 'Not possible: the timeline could not be read.'
              : report
                ? `Look for ${report} in your downloads.`
                : 'A replay file that leads to the fault. Nothing about you.'
          }
          preview={notes}
          palette={palette}
          onPick={
            saveReport &&
            (() => {
              void saveReport().then(setReport);
            })
          }
        />
        <Pick
          title="Start a new piece"
          text={
            !isSaved
              ? 'Timeline and report are then gone, perhaps your settings too.'
              : saveReport
                ? 'With your settings. Timeline and report are then gone.'
                : 'With your settings. The saved timeline is then gone.'
          }
          preview={undefined}
          palette={palette}
          onPick={startAnew}
        />
      </div>
    </>
  );
}
