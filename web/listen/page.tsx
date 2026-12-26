import { useCallback, useEffect, useState, useSyncExternalStore } from 'react';

import {
  answer,
  exportJson,
  exportText,
  LABELS,
  labelsOf,
  loadAnswers,
  saveAnswers,
  startOver,
  VERDICTS,
  versionOf,
  type Answers,
  type Label,
} from './answers.ts';
import { actionFor, JUMP_SECONDS, KEY_GROUPS, type Action } from './keys.ts';
import { viewsOf } from './prepared-block.ts';
import { LOOP_SECONDS, type ListeningPlayer, type PlayerState } from './player.ts';
import type { ServedBlock, ServedSession } from './session.ts';

/** Where the block that was open last is kept over a reload. */
const LAST_BLOCK = 'listening: last block';

export function Page({ session, player }: { session: ServedSession; player: ListeningPlayer }) {
  const { blocks } = session;
  const subscribe = useCallback((listener: () => void) => player.subscribe(listener), [player]);
  const state = useSyncExternalStore(subscribe, () => player.state);
  const [answers, setAnswers] = useState(() => {
    return blocks.map((block) => loadAnswers(localStorage, block));
  });
  const [label, setLabel] = useState<Label>('1');
  const [said, setSaid] = useState('');

  const block = blocks[state.block];
  const own = answers[state.block];

  const openBlock = useCallback(
    (index: number) => {
      const next = blocks[index];
      const nextAnswers = answers[index];
      if (!next || !nextAnswers) return;
      localStorage.setItem(LAST_BLOCK, next.id);
      setLabel('1');
      player.openBlock(index, versionOf(next, nextAnswers, '1'));
    },
    [blocks, answers, player],
  );

  const keep = (index: number, changed: Answers) => {
    const target = blocks[index];
    if (!target) return;
    saveAnswers(localStorage, target, changed);
    setAnswers((all) => all.map((one, other) => (other === index ? changed : one)));
  };

  const choose = (chosen: Label) => {
    if (!block || !own) return;
    setLabel(chosen);
    player.choose(versionOf(block, own, chosen));
  };

  const act = (action: Action) => {
    if (!block || !own) return;
    const labels = labelsOf(own);
    switch (action.type) {
      case 'toggle':
        player.toggle();
        break;
      case 'choose': {
        const chosen = labels[action.index];
        if (chosen) choose(chosen);
        break;
      }
      case 'step': {
        const next = labels.at((labels.indexOf(label) + action.by) % labels.length);
        if (next) choose(next);
        break;
      }
      case 'block':
        openBlock(state.block + action.by);
        break;
      case 'jump':
        player.jump(action.seconds);
        break;
      case 'start':
        player.jumpToStart();
        break;
      case 'loop':
        player.toggleLoop();
        break;
      case 'view':
        if (viewsOf(block).length > 1) player.setView(state.view === 'mix' ? 'alone' : 'mix');
        break;
      case 'mono':
        player.setMono(!state.mono);
        break;
      case 'verdict':
        keep(state.block, answer(own, { verdicts: { ...own.verdicts, [label]: action.verdict } }));
        break;
      case 'prefer':
        keep(state.block, answer(own, { preferred: label }));
        break;
      case 'remark':
        document.getElementById(`remark-${label}`)?.focus();
        break;
    }
  };

  useEffect(() => {
    const last = blocks.findIndex(({ id }) => id === localStorage.getItem(LAST_BLOCK));
    const index = Math.max(0, last);
    const [first, itsAnswers] = [blocks[index], answers[index]];
    if (first && itsAnswers) player.openBlock(index, versionOf(first, itsAnswers, '1'));
    // Only when the page opens. Later the listener decides.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const typing = isTextField(event.target);
      if (typing && (event.key === 'Escape' || event.key === 'Enter') && !event.isComposing) {
        (event.target as HTMLElement).blur();
        return;
      }
      const action = actionFor(event, typing);
      if (!action || isForControl(event)) return;
      event.preventDefault();
      act(action);
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  });

  useEffect(() => {
    // After a click, the keyboard belongs to the shortcuts again.
    const release = ({ detail }: MouseEvent) => {
      const { activeElement } = document;
      if (detail === 0 || isTextField(activeElement)) return;
      if (activeElement instanceof HTMLElement) activeElement.blur();
    };
    window.addEventListener('click', release);
    return () => {
      window.removeEventListener('click', release);
    };
  }, []);

  if (!block || !own) return null;

  const copy = async () => {
    const text = exportText(session, answers);
    if (!text) {
      setSaid('Nothing is answered yet.');
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      setSaid('Copied.');
    } catch (error) {
      console.warn('Cannot copy the answers', error);
      setSaid('The browser refused to copy. Save the JSON file instead.');
    }
  };

  const save = () => {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(
      new Blob([exportJson(session, answers)], { type: 'application/json' }),
    );
    link.download = 'answers.json';
    link.click();
    setTimeout(() => {
      URL.revokeObjectURL(link.href);
    }, 10_000);
    setSaid('Saved as answers.json, with the key.');
  };

  const forget = () => {
    if (!confirm('Forget all answers of this session and shuffle the labels again?')) return;
    const fresh = blocks.map((one) => startOver(localStorage, one));
    setAnswers(fresh);
    setLabel('1');
    const first = fresh[state.block];
    if (first) player.choose(versionOf(block, first, '1'));
    setSaid('Forgotten.');
  };

  return (
    <>
      <header>
        <h1>{session.title}</h1>
        <p>{session.intro}</p>
        <nav aria-label="Blocks">
          {blocks.map((one, index) => (
            <button
              key={one.id}
              aria-current={index === state.block}
              onClick={() => {
                openBlock(index);
              }}
            >
              {one.title} <small>{countVerdicts(answers[index])}</small>
            </button>
          ))}
        </nav>
      </header>
      <main>
        <h2>{block.title}</h2>
        <p className="listen">{block.listen}</p>
        <Transport state={state} block={block} answers={own} act={act} player={player} />
        <Versions
          block={block}
          answers={own}
          label={label}
          choose={choose}
          keep={(changed) => {
            keep(state.block, changed);
          }}
        />
        <label className="whole">
          Remark on the block
          <input
            type="text"
            autoComplete="off"
            value={own.remark}
            onChange={({ target }) => {
              keep(state.block, answer(own, { remark: target.value }));
            }}
          />
        </label>
        <button
          disabled={own.revealed}
          onClick={() => {
            keep(state.block, { ...own, revealed: true });
          }}
        >
          Show which is which
        </button>
      </main>
      <section aria-label="Answers">
        <h2>Answers</h2>
        <p>They stay in this browser, also after a reload.</p>
        <div className="row">
          <button onClick={() => void copy()}>Copy as text</button>
          <button onClick={save}>Save as JSON, with the key</button>
          <button
            onClick={() => {
              for (const [index, one] of answers.entries()) keep(index, { ...one, revealed: true });
            }}
          >
            Show the key of every block
          </button>
          <button onClick={forget}>Start over</button>
        </div>
        <p role="status">{said}</p>
      </section>
      <section aria-label="Keys">
        <h2>Keys</h2>
        <div className="keys">
          {KEY_GROUPS.map(({ name, shortcuts }) => (
            <section key={name} aria-label={name}>
              <h3>{name}</h3>
              <dl>
                {shortcuts.map(({ keys, does }) => (
                  <div key={does}>
                    <dt>
                      {keys.map((key) => (
                        <kbd key={key}>{key}</kbd>
                      ))}
                    </dt>
                    <dd>{does}</dd>
                  </div>
                ))}
              </dl>
            </section>
          ))}
        </div>
      </section>
      <Measurements state={state} />
    </>
  );
}

interface TransportProps {
  state: PlayerState;
  block: ServedBlock;
  answers: Answers;
  act: (action: Action) => void;
  player: ListeningPlayer;
}

function Transport({ state, block, answers, act, player }: TransportProps) {
  const [volume, setVolume] = useState(1);
  const does = (action: Action) => () => {
    act(action);
  };
  const hasAlone = viewsOf(block).length > 1;
  const failed = labelsOf(answers).find((label) => {
    return versionOf(block, answers, label) === state.failure?.version;
  });
  return (
    <div className="transport">
      <div className="row">
        <button className="play" onClick={does({ type: 'toggle' })}>
          {state.playing ? 'Pause' : 'Play'}
        </button>
        <button onClick={does({ type: 'start' })}>To the start</button>
        <button onClick={does({ type: 'jump', seconds: -JUMP_SECONDS })}>−{JUMP_SECONDS} s</button>
        <button onClick={does({ type: 'jump', seconds: JUMP_SECONDS })}>+{JUMP_SECONDS} s</button>
        <button aria-pressed={state.loops} onClick={does({ type: 'loop' })}>
          Repeat {LOOP_SECONDS} s
        </button>
        <button
          aria-pressed={state.view === 'alone'}
          disabled={!hasAlone}
          onClick={does({ type: 'view' })}
        >
          Alone
        </button>
        <button aria-pressed={state.mono} onClick={does({ type: 'mono' })}>
          Mono
        </button>
        <output className="time" aria-label="Position">
          {clockTime(state.position)}
        </output>
        <label>
          Volume
          <input
            type="range"
            autoComplete="off"
            min="0"
            max="1"
            step="0.01"
            value={volume}
            onChange={({ target }) => {
              setVolume(target.valueAsNumber);
              player.setVolume(target.valueAsNumber);
            }}
          />
        </label>
      </div>
      <p className="status" role="status">
        <Status state={state} label={failed} />
      </p>
    </div>
  );
}

function Status({ state, label }: { state: PlayerState; label: Label | undefined }) {
  if (state.failure) {
    const { reason } = state.failure;
    return (
      <strong>
        This block cannot be played. {label && `Version ${label}: `}
        {reason}
      </strong>
    );
  }
  if (state.prepared < 1) return `Preparing: ${Math.floor(state.prepared * 100)} %`;
  if (state.clipped > 0) return 'Some peaks were too loud and are cut off.';
  return '';
}

interface VersionsProps {
  block: ServedBlock;
  answers: Answers;
  label: Label;
  choose: (label: Label) => void;
  keep: (answers: Answers) => void;
}

function Versions({ block, answers, label: heard, choose, keep }: VersionsProps) {
  return (
    <ul className="versions">
      {labelsOf(answers).map((label) => (
        <li key={label} className={label === heard ? 'heard' : ''}>
          <button
            className="label"
            aria-pressed={label === heard}
            onClick={() => {
              choose(label);
            }}
          >
            {label}
          </button>
          <span className="verdicts" role="group" aria-label={`Verdict on ${label}`}>
            {VERDICTS.map((verdict) => {
              const isGiven = answers.verdicts[label] === verdict;
              return (
                <button
                  key={verdict}
                  aria-pressed={isGiven}
                  onClick={() => {
                    const given = isGiven ? undefined : verdict;
                    const verdicts = { ...answers.verdicts, [label]: given };
                    keep(answer(answers, { verdicts }));
                  }}
                >
                  {verdict}
                </button>
              );
            })}
          </span>
          <button
            aria-pressed={answers.preferred === label}
            aria-label={`Prefer ${label}`}
            onClick={() => {
              const preferred = answers.preferred === label ? undefined : label;
              keep(answer(answers, { preferred }));
            }}
          >
            preferred
          </button>
          <input
            type="text"
            id={`remark-${label}`}
            aria-label={`Remark on ${label}`}
            placeholder="Remark"
            autoComplete="off"
            value={answers.remarks[label] ?? ''}
            onChange={({ target }) => {
              const remarks = { ...answers.remarks, [label]: target.value };
              keep(answer(answers, { remarks }));
            }}
          />
          <span className="key">{answers.revealed && describeVersion(block, answers, label)}</span>
        </li>
      ))}
    </ul>
  );
}

function Measurements({ state }: { state: PlayerState }) {
  const { gaps, missing, lowestReserve, speed } = state;
  return (
    <footer>
      Gaps: {gaps}
      {gaps > 0 && ` (${missing.toFixed(1)} s)`}. Least reserve in this block:{' '}
      {lowestReserve === undefined ? '-' : `${lowestReserve.toFixed(1)} s`}. Slowest engine:{' '}
      {speed === undefined ? '-' : `${Math.round(speed)} times real time`}.
    </footer>
  );
}

function describeVersion(block: ServedBlock, answers: Answers, label: Label): string {
  const version = block.versions[versionOf(block, answers, label)];
  if (!version) return '';
  const twin = LABELS.find((other, index) => {
    return other !== label && answers.key[index] === version.id;
  });
  const build = version.build === version.engine ? version.build.slice(0, 7) : version.build;
  return `${version.name} (${build})${twin ? `, the same as ${twin}` : ''}`;
}

function countVerdicts(answers: Answers | undefined): string {
  if (!answers) return '';
  const given = Object.values(answers.verdicts).filter(Boolean);
  return `${given.length}/${answers.key.length}`;
}

function isTextField(target: EventTarget | null): boolean {
  return target instanceof HTMLInputElement && target.type === 'text';
}

/** Whether somebody who goes through the page with Tab presses a button or moves the slider. */
function isForControl({ target, key }: KeyboardEvent): boolean {
  if (target instanceof HTMLButtonElement) return key === ' ';
  return target instanceof HTMLInputElement && /^(Arrow|Home)/.test(key);
}

function clockTime(seconds: number): string {
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}
