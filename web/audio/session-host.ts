import type { PageMessage, SessionMessage } from './messages';
import loadEngine, { LiveSession } from './wasm/soundscape_wasm';

/** Frames per chunk of audio: 21 ms. */
const CHUNK_FRAMES = 1024;

/** Chunks between the session and the player: playback runs about 200 ms ahead. */
const CHUNKS = 10;

/** Runs a session for the page at the other end of this Worker. */
export function serveSession(scope: DedicatedWorkerGlobalScope): void {
  const post = (message: SessionMessage) => {
    scope.postMessage(message);
  };
  const fail = (error: unknown) => {
    console.error('The session failed', error);
    post({ type: 'failed', reason: reasonOf(error) });
  };

  let session: Promise<LiveSession> | undefined;

  const start = async (seed: number, player: MessagePort) => {
    await loadEngine();
    const live = new LiveSession(seed);
    const fill = (chunk: Float32Array<ArrayBuffer>) => {
      live.render(chunk);
      player.postMessage(chunk, [chunk.buffer]);
      const updates = live.takeUpdates();
      if (updates.length > 0) post({ type: 'updates', updates });
    };
    // Every chunk the player has used comes back to be filled again, so consumption alone drives
    // playback. No timer is involved.
    player.onmessage = ({ data }: MessageEvent<Float32Array<ArrayBuffer>>) => {
      try {
        fill(data);
      } catch (error) {
        player.close();
        fail(error);
      }
    };
    for (let i = 0; i < CHUNKS; i++) fill(new Float32Array(2 * CHUNK_FRAMES));
    console.debug('Session started with seed', seed);
    post({ type: 'started' });
    return live;
  };

  scope.addEventListener('message', ({ data }: MessageEvent<PageMessage>) => {
    switch (data.type) {
      case 'start':
        session = start(data.seed, data.player);
        session.catch(fail);
        break;
      case 'command': {
        const { id, command } = data;
        // Commands sent while the engine loads wait for it, in order.
        session?.then(
          (live) => {
            try {
              live.execute(command);
              post({ type: 'done', id });
            } catch (error) {
              console.warn('Refused', command, error);
              post({ type: 'refused', id, reason: reasonOf(error) });
            }
          },
          () => {
            post({ type: 'refused', id, reason: 'the session is not running' });
          },
        );
        break;
      }
    }
  });
}

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
