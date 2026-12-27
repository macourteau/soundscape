import type { PlayerReport } from '../audio/chunk-queue';
import type { Command, SeekChoice, TimedEvent, Update } from '../audio/messages';
import { Playback } from '../audio/playback';
import { createCompanion } from '../audio/companion';
import type { LoadProgress, LoadRequest, PrepareProgress } from './messages';

const FRAMES_PER_MS = 48;

function find<T extends Element>(id: string, type: new () => T): T {
  const element = document.getElementById(id);
  if (!(element instanceof type)) throw new Error(`#${id} is missing`);
  return element;
}

function show(id: string, value: string): void {
  find(id, HTMLElement).textContent = value;
}

const log = find('log', HTMLPreElement);
function note(text: string): void {
  const hidden = document.hidden ? ' (hidden)' : '';
  log.append(`${new Date().toLocaleTimeString()}${hidden}  ${text}\n`);
  log.scrollTop = log.scrollHeight;
  console.debug(text);
}

const playButton = find('play', HTMLButtonElement);
const drone = find('drone', HTMLInputElement);
const tempo = find('tempo', HTMLInputElement);
const volume = find('volume', HTMLInputElement);
const load = find('load', HTMLInputElement);
const useCompanion = find('companion', HTMLInputElement);
const companion = createCompanion();
const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });

let playback: Playback | undefined;
let analyser: AnalyserNode | undefined;

// ---------------------------------------------------------------- playback

function start(): Playback {
  const listener = { onUpdates, onReport, onStart, onNotSaving, onStopped, onFailure };
  const created = new Playback(1, listener, worker);
  created.setVolume(volume.valueAsNumber);
  analyser = new AnalyserNode(created.context);
  created.output.connect(analyser);
  created.context.addEventListener('statechange', () => {
    note(`Audio context: ${created.context.state}`);
    showContext(created.context);
  });
  return created;
}

function showContext(context: AudioContext): void {
  const latency = Math.round(context.outputLatency * 1000);
  show('context', `${context.state}, ${context.sampleRate} Hz, output latency ${latency} ms`);
}

async function setPlaying(playing: boolean): Promise<void> {
  playback ??= start();
  playButton.textContent = playing ? 'Pause' : 'Play';
  navigator.mediaSession.playbackState = playing ? 'playing' : 'paused';
  const companionRuns = playing && useCompanion.checked;
  const change = playing ? playback.play() : playback.pause();
  if (companionRuns) await companion.play();
  else companion.pause();
  await change;
}

function request(playing: boolean): void {
  setPlaying(playing).catch((error: unknown) => {
    note(`Failed: ${String(error)}`);
  });
}

function expectDone(command: Promise<void> | undefined): void {
  command?.catch((error: unknown) => {
    note(`Refused: ${String(error)}`);
  });
}

function send(command: Command): void {
  expectDone(playback?.send(command));
}

playButton.addEventListener('click', () => {
  request(!playback?.playing);
});
drone.addEventListener('change', () => {
  const level = drone.checked ? 600 : 0;
  send({ setControl: { level: { element: 'drone', range: { low: level, high: level } } } });
});
tempo.addEventListener('change', () => {
  send({ setControl: { tempo: tempo.valueAsNumber * 1000 } });
});
volume.addEventListener('input', () => {
  playback?.setVolume(volume.valueAsNumber);
});
load.addEventListener('change', () => {
  const message: LoadRequest = { type: 'load', on: load.checked };
  worker.postMessage(message);
});
useCompanion.addEventListener('change', () => {
  if (playback?.playing) request(true);
});

// ---------------------------------------------------------------- seeking

const FRAMES_PER_SECOND = 48_000;
const target = find('target', HTMLInputElement);
let planned: TimedEvent[] = [];

for (const button of document.querySelectorAll<HTMLButtonElement>('[data-back]')) {
  button.addEventListener('click', () => {
    expectDone(playback?.seekBack(Number(button.dataset.back)));
  });
}
for (const button of document.querySelectorAll<HTMLButtonElement>('[data-choice]')) {
  button.addEventListener('click', () => {
    send({ choose: button.dataset.choice as SeekChoice });
  });
}
find('go', HTMLButtonElement).addEventListener('click', () => {
  expectDone(playback?.seek(target.valueAsNumber * FRAMES_PER_SECOND));
});
find('cancel', HTMLButtonElement).addEventListener('click', () => {
  send('cancelSeek');
});
find('return', HTMLButtonElement).addEventListener('click', () => {
  send('return');
});
find('prepare', HTMLButtonElement).addEventListener('click', () => {
  const preparing = new Worker(new URL('./prepare.ts', import.meta.url), { type: 'module' });
  preparing.addEventListener('message', ({ data }: MessageEvent<PrepareProgress>) => {
    show('prepared', `${data.minutes} min${data.done ? ', done' : ''}`);
    // Its hold on the storage ends with it.
    if (data.done) preparing.terminate();
  });
});

function inSeconds(time: number): string {
  return `${(time / FRAMES_PER_SECOND).toFixed(1)} s`;
}

function onStart(opening: string): void {
  show('opening', opening);
}

function onNotSaving(reason: string): void {
  show('saving', `no: ${reason}`);
  note(`Not saving: ${reason}`);
}

// ---------------------------------------------------------------- measurements

let report: PlayerReport | undefined;
let zero = { gaps: 0, missingFrames: 0, playedFrames: 0 };
let lowest = Infinity;
let hiddenGaps = 0;
let hiddenMs = 0;
let hiddenSince: number | undefined;

function onReport(next: PlayerReport): void {
  const newGaps = next.gaps - (report?.gaps ?? 0);
  report = next;
  lowest = Math.min(lowest, next.lowestReserveFrames);
  if (newGaps > 0) {
    if (document.hidden) hiddenGaps += newGaps;
    note(`Gap ${next.gaps}`);
  }
  showMeasurements();
}

function showMeasurements(): void {
  if (!report) return;
  show('position', inSeconds(playback?.position ?? 0));
  const ms = (frames: number) => `${Math.round(frames / FRAMES_PER_MS)} ms`;
  show('played', `${Math.round((report.playedFrames - zero.playedFrames) / 48_000)} s`);
  show('gaps', String(report.gaps - zero.gaps));
  show('missing', ms(report.missingFrames - zero.missingFrames));
  show('reserve', ms(report.reserveFrames));
  show('lowest', lowest === Infinity ? '' : ms(lowest));
  const current = hiddenSince === undefined ? 0 : performance.now() - hiddenSince;
  show('hidden', `${Math.round((hiddenMs + current) / 1000)} s`);
  show('hidden-gaps', String(hiddenGaps));
  if (analyser) {
    const samples = new Float32Array(analyser.fftSize);
    analyser.getFloatTimeDomainData(samples);
    const peak = samples.reduce((peak, sample) => Math.max(peak, Math.abs(sample)), 0);
    show('peak', peak.toFixed(3));
  }
}

find('reset', HTMLButtonElement).addEventListener('click', () => {
  if (report) zero = report;
  lowest = Infinity;
  hiddenGaps = 0;
  hiddenMs = 0;
  showMeasurements();
});

document.addEventListener('visibilitychange', () => {
  if (document.hidden) {
    hiddenSince = performance.now();
  } else if (hiddenSince !== undefined) {
    hiddenMs += performance.now() - hiddenSince;
    hiddenSince = undefined;
  }
  note(document.hidden ? 'Tab hidden' : 'Tab visible');
});

function onUpdates(updates: Update[]): void {
  for (const update of updates) follow(update);
  show('planned', String(planned.filter(({ event }) => 'noteOn' in event).length));
}

function follow(update: Update): void {
  if (update === 'seekFailed') {
    note('The seek failed');
  } else if ('event' in update) {
    const { time, event } = update.event;
    if (!('tempo' in event)) note(`At ${inSeconds(time)}: ${JSON.stringify(event)}`);
    planned = planned.filter((next) => next.time > time);
  } else if ('planned' in update) {
    const { from, events } = update.planned;
    planned = [...planned.filter(({ time }) => time < from), ...events];
  } else if ('cut' in update) {
    note(`A branch starts at ${inSeconds(update.cut)}`);
    planned = planned.filter(({ time }) => time < update.cut);
  } else if ('timeline' in update) {
    const { end, events, changes } = update.timeline;
    note(`Timeline up to ${inSeconds(end)}: ${events.length} events, ${changes.length} changes`);
    planned = [];
  } else if ('controls' in update) {
    for (const change of update.controls) {
      if ('tempo' in change) tempo.valueAsNumber = change.tempo / 1000;
      if ('level' in change && change.level.element === 'drone') {
        drone.checked = change.level.range.high > 0;
      }
    }
  } else if ('change' in update) {
    const { time, change } = update.change;
    note(`At ${inSeconds(time)}: ${JSON.stringify(change)}`);
  } else if ('moved' in update) {
    note(`Playback moves to ${inSeconds(update.moved.time)}`);
  } else if ('seek' in update) {
    const seek = update.seek;
    const state = seek?.asking ? 'asking' : 'on its way';
    show('seek', seek ? `to ${inSeconds(seek.target)}, ${state}, ${seek.percent}% ready` : 'none');
  } else if ('offer' in update) {
    const offer = update.offer;
    const choices = offer?.choices ? ', or choose differently' : '';
    show('offer', offer ? `return to ${inSeconds(offer.origin)}${choices}` : 'none');
  } else if ('reach' in update) {
    show('reach', inSeconds(update.reach.earliest));
    if (update.reach.saved) show('saving', 'yes');
  }
}

function onStopped(): void {
  note('The browser stopped the sound');
  request(false);
}

function onFailure(reason: string): void {
  note(`Playback failed: ${reason}`);
}

worker.addEventListener('message', ({ data }: MessageEvent<LoadProgress | { type: 'other' }>) => {
  if (data.type === 'loadProgress') show('background', `${Math.round(data.seconds)} s`);
});

// ---------------------------------------------------------------- media keys and headphones

navigator.mediaSession.metadata = new MediaMetadata({ title: 'Playback checks' });
const mediaActions: [MediaSessionAction, () => void][] = [
  [
    'play',
    () => {
      request(true);
    },
  ],
  [
    'pause',
    () => {
      request(false);
    },
  ],
  [
    'previoustrack',
    () => {
      expectDone(playback?.seekBack(30));
    },
  ],
  ['nexttrack', () => undefined],
];
for (const [action, act] of mediaActions) {
  navigator.mediaSession.setActionHandler(action, () => {
    note(`Media key: ${action}`);
    act();
  });
}

companion.addEventListener('pause', () => {
  if (playback?.playing && useCompanion.checked) note('The browser paused the audio element');
});

async function showOutputs(): Promise<void> {
  const devices = await navigator.mediaDevices.enumerateDevices();
  const outputs = devices.filter((device) => device.kind === 'audiooutput');
  show('outputs', String(outputs.length));
}
navigator.mediaDevices.addEventListener('devicechange', () => {
  note('The browser reports a device change');
  void showOutputs();
});
void showOutputs();
