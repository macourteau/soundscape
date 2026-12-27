import { useState } from 'react';
import { usePage } from '../page';
import type { SeekChoice } from '../../audio/messages';
import { SAMPLE_RATE } from '../session/sound';
import { type ChangeMark, marksBetween } from '../state/marks';
import type { AskedSeek } from '../state/seeking';
import { useStore } from '../state/store';
import type { Palette } from '../timeline/palette';
import { previewOfChoice } from '../timeline/preview';
import { changedThing, duration, listed, pressedThing } from '../words';
import { Pick, Question } from './Pick';

const CHOICES: Record<SeekChoice, readonly [title: string, text: string]> = {
  replayChanges: ['Replay my changes', 'They happen again at the same moments.'],
  keepCurrent: ['Keep current settings', 'The same stretch, with the controls as they are now.'],
  restoreEarlier: ['Go back to the settings from then', 'And hold them there.'],
};

/** Asks which settings a seek should use. The sound carries on until there is an answer. */
export function SeekQuestion({ palette }: { palette: Palette }) {
  const { model, seeking } = usePage();
  const asked = useStore(seeking.asked, (asked) => asked);
  // The question stands still, although the sound carries on.
  const [previews] = useState(() => {
    const { drawn, position } = model;
    return (
      asked && {
        replayChanges: previewOfChoice('replayChanges', drawn, asked.to, position),
        keepCurrent: previewOfChoice('keepCurrent', drawn, asked.to, position),
        restoreEarlier: previewOfChoice('restoreEarlier', drawn, asked.to, position),
      }
    );
  });
  const [text] = useState(() => (asked ? whatChanged(model.drawn.marks, asked) : ''));
  if (!asked) return undefined;
  return (
    <>
      <Question
        title={`Go back ${duration(asked.from - asked.to)} with which settings?`}
        text={`${text} The sound carries on until you choose.`}
        leave="Stay where I am"
        onLeave={() => {
          seeking.cancel();
        }}
      />
      <div className="picks">
        {(['replayChanges', 'keepCurrent', 'restoreEarlier'] as const).map((choice) => (
          <Pick
            key={choice}
            title={CHOICES[choice][0]}
            text={CHOICES[choice][1]}
            preview={previews?.[choice]}
            palette={palette}
            onPick={() => {
              seeking.choose(choice);
            }}
          />
        ))}
      </div>
    </>
  );
}

/** What the listener did since the moment that a seek goes to. */
function whatChanged(marks: ChangeMark[], { from, to }: AskedSeek): string {
  const since = marksBetween(marks, to, Math.max(from, to));
  const things = since.flatMap(({ pressed, changes }) => {
    if (!pressed) return changes.map(changedThing);
    return typeof pressed.what === 'object' ? ['the scene'] : [];
  });
  const presses = since.flatMap(({ pressed }) =>
    pressed && typeof pressed.what === 'string' ? [pressedThing(pressed)] : [],
  );
  const parts = [
    things.length > 0 && `changed ${listed([...new Set(things)])}`,
    presses.length > 0 && `pressed ${listed([...new Set(presses)])}`,
  ].filter(Boolean);
  return parts.length > 0
    ? `Since then you ${parts.join(' and ')}.`
    : 'The settings have changed since then.';
}

/** After a seek in a hidden tab, offers what could not be asked then. */
export function Returned({ palette }: { palette: Palette }) {
  const { model, seeking } = usePage();
  const [{ previews, title, distance }] = useState(() => {
    const { drawn, position, session } = model;
    const origin = (session.value.offer?.origin ?? 0) / SAMPLE_RATE;
    const asked = seeking.asked.value;
    const back = asked ? asked.from - asked.to : origin - position;
    const recent = Math.max(drawn.start, origin - 300);
    return {
      previews: {
        keep: previewOfChoice('keepCurrent', drawn, position, origin),
        restore: previewOfChoice('restoreEarlier', drawn, position, origin),
        home: previewOfChoice('replayChanges', drawn, recent, origin),
      },
      title: `You went back ${duration(back)} while away`,
      distance: duration(origin - position),
    };
  });
  return (
    <>
      <Question
        title={title}
        text="Your changes are being replayed. You can choose differently."
        leave="Leave it as it is"
        onLeave={() => {
          seeking.chooseLate('replayChanges');
        }}
      />
      <div className="picks">
        <Pick
          title="Keep the settings from before"
          text="The controls as they were when the seek began."
          preview={previews.keep}
          palette={palette}
          onPick={() => {
            seeking.chooseLate('keepCurrent');
          }}
        />
        <Pick
          title={CHOICES.restoreEarlier[0]}
          text={CHOICES.restoreEarlier[1]}
          preview={previews.restore}
          palette={palette}
          onPick={() => {
            seeking.chooseLate('restoreEarlier');
          }}
        />
        <Pick
          title="Return to where I was"
          text={`${distance} later, where the seek began.`}
          preview={previews.home}
          palette={palette}
          onPick={() => {
            seeking.goHome();
          }}
        />
      </div>
    </>
  );
}
