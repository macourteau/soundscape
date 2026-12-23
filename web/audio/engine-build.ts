import loadEngine from './wasm/soundscape_wasm';

let loading: Promise<string> | undefined;

/**
 * Loads the engine. Returns an identifier of the build: a digest of the engine itself, so it
 * changes exactly when the engine does.
 */
export function loadEngineBuild(): Promise<string> {
  return (loading ??= load());
}

async function load(): Promise<string> {
  const response = await fetch(new URL('./wasm/soundscape_wasm_bg.wasm', import.meta.url));
  if (!response.ok) throw new Error(`the engine could not be loaded: ${response.status}`);
  const code = await response.arrayBuffer();
  await loadEngine({ module_or_path: code });
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', code));
  return Array.from(digest, (byte) => byte.toString(16).padStart(2, '0')).join('');
}
