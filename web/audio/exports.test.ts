import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeAll, describe, expect, test } from 'vitest';
import { MemoryFolder, samplesOf } from './memory-folder';
import type { Command, ControlChange } from './messages';
import { failureReport, replayText } from './replay-file';
import {
  initSync,
  LiveRecording,
  LiveSession,
  type SaveFormat,
  type SaveManner,
} from './wasm/soundscape_wasm';

const SECOND = 48_000;
const CHUNK = 1024;
/** While it plays, the music is written so far ahead. What the listener changes applies from there. */
const AHEAD = 128;

/** Samples by which live sound comes later than its notes. Files make up for that. */
const LATENCY = 340;

/** Quieter than any 16-bit file can hold: 100 dB below full scale. */
const INAUDIBLE = 1e-5;

const SEED = 9;

beforeAll(() => {
  const module = readFileSync(new URL('./wasm/soundscape_wasm_bg.wasm', import.meta.url));
  initSync({ module });
});

/** Plays on for some seconds, or up to the end of the chunk after that. Returns the chunks. */
function play(session: LiveSession, seconds: number): Float32Array[] {
  const chunks: Float32Array[] = [];
  for (let frames = 0; frames < seconds * SECOND; frames += CHUNK) {
    while (session.work() !== 'done') continue;
    const chunk = new Float32Array(2 * CHUNK);
    session.render(chunk);
    chunks.push(chunk);
  }
  return chunks;
}

/**
 * How much a file differs from what was heard, in parts of its power, on the left. The file is made
 * with more care, above all for the reverb, so they are not the same sample by sample. Sounds that
 * have nothing to do with each other differ by twice their power.
 */
function unlikeness(file: Float32Array, heard: Float32Array[], from: number, to: number): number {
  let [power, difference] = [0, 0];
  for (let frame = from; frame < to; frame++) {
    const place = frame + LATENCY;
    const sample = heard[Math.floor(place / CHUNK)]?.[place % CHUNK] ?? NaN;
    const saved = file[2 * frame] ?? NaN;
    power += saved ** 2;
    difference += (saved - sample) ** 2;
  }
  expect(power / (to - from)).toBeGreaterThan(1e-5);
  return difference / power;
}

/** Exports a stretch, given in samples, as the page does. */
function save(
  session: LiveSession,
  [from, to]: [number, number],
  format: SaveFormat,
  manner: SaveManner,
): { folder: MemoryFolder; progress: number[] } {
  const folder = new MemoryFolder();
  const saving = session.exportStretch(from, to, format, manner, folder);
  const progress = [saving.percent];
  while (saving.work()) {
    if (saving.percent !== progress.at(-1)) progress.push(saving.percent);
  }
  return { folder, progress };
}

/** Renders the sound and the notes with the command line. Returns the files and what it says. */
function render(
  option: 'changes' | 'replay',
  text: string,
  rest: string[],
): { files: Map<string, Uint8Array>; said: string } {
  const folder = mkdtempSync(join(tmpdir(), 'soundscape-'));
  try {
    const input = join(folder, 'input.json');
    writeFileSync(input, text);
    const command = ['run', '--quiet', '--package', 'soundscape-cli', '--', 'render'];
    const what = [`--${option}`, input, '--mix', '--midi', '--out', folder];
    const { status, stderr } = spawnSync('cargo', [...command, ...what, ...rest]);
    const said = stderr.toString();
    if (status !== 0) throw new Error(said);
    const names = ['mix.wav', 'notes.mid'];
    return { files: new Map(names.map((name) => [name, readFileSync(join(folder, name))])), said };
  } finally {
    rmSync(folder, { recursive: true });
  }
}

describe('the page and the command line give the same files', () => {
  /** What the timeline as shown says after a seek and a change. Moments are starts of chunks. */
  const changes: [chunk: number, ControlChange][] = [
    [100, { tempo: 97_000 }],
    [700, { brightness: 900 }],
    [800, { level: { element: 'drone', range: { low: 0, high: 0 } } }],
  ];
  // Neither of them is the start of a block.
  const stretch: [number, number] = [592_345, 899_999];
  let session: LiveSession;

  beforeAll(() => {
    session = new LiveSession(SEED, [], false);
    session.execute({ setPaused: false });
    let played = 0;
    const playUntil = (chunk: number) => {
      play(session, ((chunk - played) * CHUNK) / SECOND);
      played = chunk;
    };
    for (const [chunk, change] of changes.slice(0, 2)) {
      playUntil(chunk);
      session.execute({ setControl: change });
    }
    // This one is left behind when the seek starts another branch.
    playUntil(760);
    session.execute({ setControl: { tempo: 40_000 } });
    playUntil(960);
    session.execute({ seek: { to: 750 * CHUNK, hidden: false } });
    session.execute({ choose: 'restoreEarlier' });
    playUntil(961);
    // Playback is at the start of chunk 751 now.
    played = 751;
    for (const [chunk, change] of changes.slice(2)) {
      playUntil(chunk);
      session.execute({ setControl: change });
    }
    playUntil(900);
  });

  function saveNatively(manner: string): Map<string, Uint8Array> {
    const timed = changes.map(([chunk, set]) => {
      return { at: String((chunk * CHUNK + AHEAD) / SECOND), set };
    });
    const [from, to] = stretch;
    const where = ['--start', String(from / SECOND), '--length', String((to - from) / SECOND)];
    const what = ['--seed', String(SEED), '--as', manner];
    return render('changes', JSON.stringify(timed), [...where, ...what]).files;
  }

  test.each([
    ['asHeard', 'heard'],
    ['finishedPiece', 'finished-piece'],
  ] as const)('%s', { timeout: 120_000 }, (manner, option) => {
    const native = saveNatively(option);
    const notes = save(session, stretch, 'midi', manner).folder;
    expect([...notes.files.keys()]).toEqual(['notes.mid']);
    expect([...notes.read('notes.mid')]).toEqual([...(native.get('notes.mid') ?? [])]);

    const { folder, progress } = save(session, stretch, 'audio', manner);
    expect([...folder.files.keys()]).toEqual(['mix.wav']);
    const page = samplesOf(folder.read('mix.wav'));
    const commandLine = samplesOf(native.get('mix.wav') ?? new Uint8Array());
    expect(page.length).toBe(commandLine.length);
    expect(page.length).toBeGreaterThan(2 * (stretch[1] - stretch[0]));
    let [loudest, difference] = [0, 0];
    commandLine.forEach((sample, index) => {
      loudest = Math.max(loudest, Math.abs(sample));
      difference = Math.max(difference, Math.abs(sample - (page[index] ?? NaN)));
    });
    expect(loudest).toBeGreaterThan(0.02);
    expect(difference).toBeLessThan(INAUDIBLE);

    expect(progress).toEqual(Array.from({ length: 101 }, (_, percent) => percent));
  });
});

test('a replay file gives the whole evening again', { timeout: 120_000 }, () => {
  let saved: Uint8Array | undefined;
  let session = new LiveSession(SEED, [], true, 'Everyday');
  const listen = (seconds: number, ...commands: Command[]) => {
    const heard = play(session, seconds);
    for (let save; (save = session.takeSave());) saved = save.history;
    for (const command of commands) session.execute(command);
    return heard;
  };
  const slider = (brightness: number): Command => ({ setControl: { brightness } });
  const own: Command = {
    changeScene: { name: 'Mine', controls: [{ tempo: 80_000 }, { reverb: 900 }] },
  };
  listen(0, { setPaused: false });
  const first = listen(4, slider(500));
  for (let step = 1; step < 20; step++) first.push(...listen(0.05, slider(500 + 10 * step)));
  first.push(...listen(3, own), ...listen(4, 'cancelSceneChange'), ...listen(1));
  listen(3, 'stayLikeThis');
  listen(5, 'moveOn');
  listen(8, { seek: { to: 12 * SECOND, hidden: false } }, { choose: 'replayChanges' });
  listen(6, { setControl: { level: { element: 'drone', range: { low: 0, high: 200 } } } });
  // Up to the save after a minute.
  listen(43);

  // The page is closed, and opened again.
  if (!saved) throw new Error('nothing was saved');
  session = LiveSession.open(saved);
  // It fades in for four seconds, which the file does not.
  listen(4, own);
  listen(5);

  const { files, said } = render('replay', replayText(session.replay()), []);
  // Both are built from the same engine, and know it.
  expect(said).not.toContain('version');
  const { length } = session.replay();
  const notes = save(session, [0, length], 'midi', 'asHeard').folder.read('notes.mid');
  expect(notes.length).toBeGreaterThan(500);
  expect([...(files.get('notes.mid') ?? [])]).toEqual([...notes]);

  const mix = samplesOf(files.get('mix.wav') ?? new Uint8Array());
  expect(mix.length).toBe(2 * length);
  // Before the moment that the seek went to, it also sounds the same, between the fades of the file.
  for (let second = 2; second < 12; second++) {
    const unlike = unlikeness(mix, first, second * SECOND, (second + 1) * SECOND);
    expect(unlike, `second ${second}`).toBeLessThan(0.4);
  }
});

test('the report of a failure leads the command line past it', { timeout: 60_000 }, async () => {
  const session = new LiveSession(SEED, [], false);
  play(session, 4);
  // This may be what the engine fails at.
  session.execute({ setControl: { tempo: 97_000 } });
  const { time } = session;
  const { file } = failureReport(session.replayAhead(), time, 'too loud');

  const { files, said } = render('replay', await file.text(), []);
  expect(said).toContain('Playback failed after 0:04: too loud');
  // The cause can lie in notes that were planned ahead.
  const frames = samplesOf(files.get('mix.wav') ?? new Uint8Array()).length / 2;
  expect(frames).toBe(time + 20 * SECOND);

  // The change counts, as it would have in the page.
  play(session, 21);
  const page = save(session, [0, time + 20 * SECOND], 'midi', 'asHeard').folder;
  expect([...(files.get('notes.mid') ?? [])]).toEqual([...page.read('notes.mid')]);
});

test('a stretch as heard holds what the listener heard', () => {
  const session = new LiveSession(SEED, [], false);
  const heard = play(session, 12);
  const start = 2 * SECOND;
  const { folder } = save(session, [start, 100 * SECOND], 'audio', 'asHeard');
  const saved = samplesOf(folder.read('mix.wav'));
  // It ends where the timeline does.
  expect(saved.length).toBe(2 * (heard.length * CHUNK - start));
  const file = new Float32Array(2 * start + saved.length);
  file.set(saved, 2 * start);
  for (let second = 5; second < 9; second++) {
    const unlike = unlikeness(file, heard, second * SECOND, (second + 1) * SECOND);
    expect(unlike, `second ${second}`).toBeLessThan(0.4);
  }
});

test('nothing is saved where nothing was played, or when a file cannot be written', () => {
  const session = new LiveSession(SEED, [], false);
  play(session, 10);
  const folder = new MemoryFolder();
  expect(() => {
    session.exportStretch(11 * SECOND, 20 * SECOND, 'audio', 'asHeard', folder);
  }).toThrow('nothing was played there');

  folder.limit = 300_000;
  const saving = session.exportStretch(0, 10 * SECOND, 'audio', 'asHeard', folder);
  expect(() => {
    while (saving.work()) continue;
  }).toThrow('the disk is full');
});

test('an earlier visit is exported with the notes that were played', { timeout: 120_000 }, () => {
  const first = new LiveSession(SEED, [], true);
  play(first, 121);
  let history: Uint8Array = new Uint8Array();
  for (let save; (save = first.takeSave());) history = save.history;
  const session = LiveSession.open(history);

  const stretch: [number, number] = [62 * SECOND, 92 * SECOND];
  const notes = save(session, stretch, 'midi', 'asHeard').folder.read('notes.mid');
  const where = ['--seed', String(SEED), '--start', '62', '--length', '30'];
  const native = render('changes', '[]', where).files.get('notes.mid');
  expect(notes.length).toBeGreaterThan(200);
  expect([...notes]).toEqual([...(native ?? [])]);
});

test('a recording holds the chunks that were heard, and joins them where playback moved', () => {
  const folder = new MemoryFolder();
  const recording = new LiveRecording(folder);
  const chunk = (level: number) => new Float32Array(2 * CHUNK).fill(level);
  for (let index = 0; index < 300; index++) recording.add(chunk(0.5));
  recording.cut();
  for (let index = 0; index < 300; index++) recording.add(chunk(-0.5));
  recording.finish();

  const samples = samplesOf(folder.read('recording.wav'));
  expect(samples.length).toBe(600 * 2 * CHUNK);
  const left = samples.filter((_, index) => index % 2 === 0);
  const steps = left.map((sample, index) => Math.abs(sample - (left[index - 1] ?? 0)));
  expect(Math.max(...steps.slice(250 * CHUNK, 350 * CHUNK))).toBeLessThan(0.01);
  expect(left[299 * CHUNK]).toBeCloseTo(0.5, 6);
  expect(left[302 * CHUNK]).toBeCloseTo(-0.5, 6);
});
