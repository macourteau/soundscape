import type { Replay } from './wasm/soundscape_wasm';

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
