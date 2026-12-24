import type { FinishedFile } from './messages';
import type { Replay, SampleTime } from './wasm/soundscape_wasm';

export function replayFile(replay: Replay): FinishedFile {
  const name = 'replay.json';
  return { name, file: new File([replayText(replay)], name, { type: 'application/json' }) };
}

/**
 * A replay file that leads to a failure, from what was known when the session last played: its
 * recipe and the moment it had reached. The names of scenes stay out of it, because the listener
 * may have made them up.
 */
export function failureReport(recipe: Replay, time: SampleTime, reason: string): FinishedFile {
  const length = Math.max(recipe.length, time);
  return replayFile({ ...recipe, scenes: [], length, failure: { time, reason } });
}

/** A replay file, which people can read too: every scene, setting and change has a line. */
export function replayText(replay: Replay): string {
  const fields = Object.entries(replay).map(([name, value]) => {
    const text = Array.isArray(value) ? linesOf(value) : JSON.stringify(value);
    return `  ${JSON.stringify(name)}: ${text}`;
  });
  return `{\n${fields.join(',\n')}\n}\n`;
}

function linesOf(items: unknown[]): string {
  if (items.length === 0) return '[]';
  return `[\n${items.map((item) => `    ${JSON.stringify(item)}`).join(',\n')}\n  ]`;
}
