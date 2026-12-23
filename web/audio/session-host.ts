import { runInBackground } from './background';
import { loadEngineBuild } from './engine-build';
import type { ControlChange, Opening, PageMessage, PlayerMessage, SessionMessage } from './messages';
import { TimelineStorage } from './storage';
import { LiveSession } from './wasm/soundscape_wasm';

/** Frames per chunk of audio: 21 ms. */
const CHUNK_FRAMES = 1024;

/** Chunks between the session and the player: playback runs about 200 ms ahead. */
const CHUNKS = 10;

/** Runs a session for the page at the other end of this Worker. */
export function serveSession(scope: DedicatedWorkerGlobalScope): void {
  let host: Promise<SessionHost> | undefined;
  const post = (message: SessionMessage) => {
    scope.postMessage(message);
  };

  scope.addEventListener('message', ({ data }: MessageEvent<PageMessage>) => {
    switch (data.type) {
      case 'start':
        host = SessionHost.start(data.seed, data.player, post);
        host.catch((error: unknown) => {
          fail(error, post);
        });
        break;
      case 'command': {
        const { id, command } = data;
        // Commands sent while the engine loads wait for it, in order.
        host?.then(
          (host) => {
            try {
              host.execute(command);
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

/** Gives a session what it needs: the player's requests, spare time and storage. */
class SessionHost {
  readonly #session: LiveSession;
  readonly #build: string;
  readonly #player: MessagePort;
  readonly #post: (message: SessionMessage) => void;
  #storage: TimelineStorage | undefined;
  /** Whether the next save starts the storage anew. */
  #replace: boolean;
  #working = false;

  static async start(
    seed: number,
    player: MessagePort,
    post: (message: SessionMessage) => void,
  ): Promise<SessionHost> {
    const build = await loadEngineBuild();
    let storage: TimelineStorage | undefined;
    try {
      storage = await TimelineStorage.open();
    } catch (error) {
      tellNotSaving(error, post);
    }
    const [session, opening] = await openSession(seed, build, storage);
    console.debug('Session started:', opening);
    const host = new SessionHost(session, build, player, post, storage, opening !== 'continued');
    post({ type: 'started', opening });
    return host;
  }

  private constructor(
    session: LiveSession,
    build: string,
    player: MessagePort,
    post: (message: SessionMessage) => void,
    storage: TimelineStorage | undefined,
    replace: boolean,
  ) {
    this.#session = session;
    this.#build = build;
    this.#player = player;
    this.#post = post;
    this.#storage = storage;
    this.#replace = replace;
    // Every chunk the player has used comes back to be filled again, so consumption alone drives
    // playback. No timer is involved.
    player.onmessage = ({ data }: MessageEvent<Float32Array<ArrayBuffer>>) => {
      this.#guard(() => {
        this.#send(this.#fill(data));
        this.#report();
      });
    };
    for (let i = 0; i < CHUNKS; i++) this.#send(this.#fill(newChunk()));
    this.#report();
  }

  /** Throws the reason if the command is refused. */
  execute(command: Parameters<LiveSession['execute']>[0]): void {
    this.#session.execute(command);
    this.#report();
  }

  #fill(chunk: Float32Array<ArrayBuffer>): Float32Array<ArrayBuffer> {
    this.#session.render(chunk);
    return chunk;
  }

  #send(message: PlayerMessage): void {
    const chunks = Array.isArray(message) ? message : [message];
    this.#player.postMessage(
      message,
      chunks.map((chunk) => chunk.buffer),
    );
  }

  /** Passes on what the session has to say, and gives it time if it needs some. */
  #report(): void {
    for (let save; (save = this.#session.takeSave()); ) {
      const written = this.#storage?.write(this.#build, save, this.#replace);
      this.#replace = false;
      save.free();
      written?.catch((error: unknown) => {
        this.#stopSaving(error);
      });
    }
    const updates = this.#session.takeUpdates();
    if (updates.length > 0) this.#post({ type: 'updates', updates });
    if (this.#working || !this.#session.hasWork()) return;
    this.#working = true;
    runInBackground(() => {
      this.#working = this.#guard(() => this.#work()) ?? false;
      return this.#working;
    });
  }

  /** Does one step of background work. Returns whether there is more. */
  #work(): boolean {
    const work = this.#session.work();
    if (work === 'moved') {
      this.#send(Array.from({ length: CHUNKS }, () => this.#fill(newChunk())));
    } else if (typeof work === 'object') {
      void this.#load(work.load);
    }
    this.#report();
    return this.#session.hasWork();
  }

  async #load(id: number): Promise<void> {
    let snapshot: Uint8Array | undefined;
    try {
      snapshot = await this.#storage?.readSnapshot(id);
    } catch (error) {
      console.error('Cannot read snapshot', id, error);
    }
    if (!snapshot) console.warn('Snapshot', id, 'is missing');
    this.#guard(() => {
      this.#session.supply(id, snapshot);
      this.#report();
    });
  }

  #stopSaving(error: unknown): void {
    if (!this.#storage) return;
    this.#storage = undefined;
    tellNotSaving(error, this.#post);
    this.#session.stopSaving();
    this.#report();
  }

  /** Runs a part of playback. If it goes wrong, playback stops and the page is told. */
  #guard<T>(run: () => T): T | undefined {
    try {
      return run();
    } catch (error) {
      this.#player.close();
      fail(error, this.#post);
      return undefined;
    }
  }
}

/** Opens the saved timeline if this build can continue it. Otherwise starts one. */
async function openSession(
  seed: number,
  build: string,
  storage: TimelineStorage | undefined,
): Promise<[LiveSession, Opening]> {
  let settings: ControlChange[] = [];
  try {
    const saved = await storage?.read();
    settings = saved?.settings ?? [];
    if (saved?.build === build) {
      return [LiveSession.open(saved.history, saved.snapshot), 'continued'];
    }
  } catch (error) {
    console.error('The saved timeline cannot be continued', error);
  }
  const session = new LiveSession(seed, settings, storage !== undefined);
  return [session, settings.length > 0 ? 'settingsKept' : 'new'];
}

function newChunk(): Float32Array<ArrayBuffer> {
  return new Float32Array(2 * CHUNK_FRAMES);
}

function tellNotSaving(error: unknown, post: (message: SessionMessage) => void): void {
  console.warn('The timeline is not saved', error);
  post({ type: 'notSaving', reason: reasonOf(error) });
}

function fail(error: unknown, post: (message: SessionMessage) => void): void {
  console.error('The session failed', error);
  post({ type: 'failed', reason: reasonOf(error) });
}

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
