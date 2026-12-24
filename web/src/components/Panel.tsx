import { type RefObject, useEffect, useEffectEvent, useLayoutEffect, useRef } from 'react';
import { usePage } from '../page';
import { useStore } from '../state/store';
import type { Palette } from '../timeline/palette';
import { useLast } from './hooks';
import { Failed } from './Failed';
import { SaveStretch } from './SaveStretch';
import { Returned, SeekQuestion } from './SeekQuestion';

/** What takes the place of the lower controls. */
export type PanelKind = 'failed' | 'seek' | 'returned' | 'stretch';

/**
 * Which panel is open. A failure goes before everything else, but not before a recording: what the
 * listener does about that is out of reach behind the panel, and lost with the page. A question
 * about a seek comes next.
 */
export function usePanelKind(): PanelKind | undefined {
  const { model, seeking, keeping, kept } = usePage();
  const hasFailed = useStore(model.failure, (failure) => failure !== undefined);
  const isRecording = useStore(keeping.recording, (recording) => recording?.isRunning ?? false);
  const hasRecording = useStore(kept.current, () => kept.isAsking);
  const isAsking = useStore(model.session, ({ seek }) => seek?.asking ?? false);
  const canChoose = useStore(model.session, ({ offer }) => offer?.choices ?? false);
  const isSettled = useStore(seeking.isOfferSettled, (isSettled) => isSettled);
  const hasStretch = useStore(keeping.stretch, (stretch) => stretch !== undefined);
  if (hasFailed) return isRecording || hasRecording ? undefined : 'failed';
  if (isAsking) return 'seek';
  if (hasStretch) return 'stretch';
  return canChoose && !isSettled ? 'returned' : undefined;
}

interface Props {
  kind: PanelKind | undefined;
  palette: Palette;
  /** Takes the focus when the panel closes and nothing else can. */
  fallback: RefObject<HTMLElement | null>;
}

/**
 * The panel over the lower controls: a question about a seek, a stretch to save, or a failure.
 *
 * It lies over the page, so nothing makes room for it, and the timeline stays in view.
 */
export function Panel({ kind, palette, fallback }: Props) {
  const { seeking, keeping } = usePage();
  const root = useRef<HTMLElement>(null);
  const opener = useRef<Element>(null);
  const shown = useLast(kind);
  const asked = useStore(seeking.asked, (asked) => asked);

  const giveFocusBack = useEffectEvent(() => {
    const before = opener.current;
    const focused = document.activeElement;
    const hadFocus = focused === document.body || root.current?.contains(focused);
    if (!hadFocus) return;
    // What was behind the panel can only take the focus once it is back in use.
    queueMicrotask(() => {
      const canTakeIt =
        before instanceof HTMLElement && before.isConnected && !before.closest('[inert]');
      const target = canTakeIt && before !== document.body ? before : fallback.current;
      target?.focus({ preventScroll: true });
    });
  });

  // The focus goes to the first answer, and back to where it was in the end.
  useLayoutEffect(() => {
    if (!kind) return;
    opener.current = document.activeElement;
    if (kind === 'seek' || kind === 'failed') {
      root.current?.querySelector<HTMLElement>('.picks button')?.focus();
    }
    return () => {
      giveFocusBack();
    };
  }, [kind]);

  const close = useEffectEvent(() => {
    if (kind === 'seek') seeking.cancel();
    if (kind === 'returned') seeking.chooseLate('replayChanges');
    if (kind === 'stretch') keeping.stretch.set(undefined);
  });
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') close();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, []);

  return (
    <section
      ref={root}
      className={`panel ${kind ? 'up' : ''}`}
      role="group"
      aria-labelledby="panel-title"
      inert={!kind}
    >
      {shown === 'failed' && <Failed palette={palette} />}
      {shown === 'seek' && <SeekQuestion key={asked?.to} palette={palette} />}
      {shown === 'returned' && <Returned palette={palette} />}
      {shown === 'stretch' && <SaveStretch palette={palette} />}
    </section>
  );
}
