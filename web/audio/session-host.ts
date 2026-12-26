import { runInBackground } from './background';
import { loadEngineBuild } from './engine-build';
import { FileStorage } from './files';
import type {
  ControlChange,
  FinishedFile,
  Opening,
  PageMessage,
  PageRequest,
  SessionMessage,
} from './messages';
import type { PlayedMessage, PlayerMessage } from './player-messages';
import { Recorder } from './recorder';
import { failureReport, replayFile } from './replay-file';
import { TimelineStorage } from './storage';
import { StretchSaver } from './stretch-saver';
import { LiveSession, type Replay } from './wasm/soundscape_wasm';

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
  const answer = async (request: PageRequest & { id: number }) => {
    const { id } = request;
    try {
      // What is asked while the engine loads waits for it, in order.
      const files = (await (await host)?.answer(request)) ?? [];
      post({ type: 'done', id, files });
    } catch (error) {
      console.warn('Refused', request, error);
      post({ type: 'refused', id, reason: reasonOf(error) });
    }
  };

  scope.addEventListener('message', ({ data }: MessageEvent<PageMessage>) => {
    switch (data.type) {
      case 'start':
        host = SessionHost.start(data.seed, data.player, post);
        host.catch((error: unknown) => {
          fail(error, undefined, post);
        });
        break;
      case 'command':
      case 'save':
      case 'cancelSaving':
      case 'replay':
      case 'record':
        void answer(data);
        break;
    }
  });
}

/** Gives a session what it needs: the player's requests, spare time and storage. */
class SessionHost {
  readonly #session: LiveSession;
  readonly #build: string;
  readonly #player: MessagePort;
  readonly #post: (message: SessionMessage) => void;
  readonly #saver: StretchSaver;
  readonly #recorder: Recorder;
  #storage: TimelineStorage | undefined;
  /** Whether the next save starts the storage anew. */
  #replace: boolean;
  #working = false;
  #hasFailed = false;
  /** What leads to the present, kept here because a failed engine cannot be asked any more. */
  #recipe: Replay;
  /** The moment up to which the session has played, in samples. */
  #time: number;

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
    if (!host.#hasFailed) post({ type: 'started', opening });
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
    this.#recipe = session.replayAhead();
    this.#time = session.time;
    const files = FileStorage.open();
    // Nobody needs files yet. Whoever does hears the reason.
    files.catch(() => undefined);
    this.#saver = new StretchSaver({
      session,
      files,
      readSnapshot: (id) => this.#readSnapshot(id),
      wake: () => {
        this.#keepWorking();
      },
      onProgress: (percent) => {
        post({ type: 'saving', percent });
      },
    });
    this.#recorder = new Recorder(files, (error, files) => {
      post({ type: 'recordingBroken', reason: reasonOf(error), files });
    });
    // Every chunk the player has used comes back to be filled again, so consumption alone drives
    // playback. No timer is involved. A recording takes what was heard from the same chunks.
    player.onmessage = ({ data }: MessageEvent<PlayedMessage>) => {
      if (data === 'replaced') {
        this.#recorder.cut();
        return;
      }
      this.#recorder.hear(data);
      this.#guard(() => {
        this.#send(this.#fill(data));
        this.#report();
      });
    };
    this.#guard(() => {
      // Playback begins with the first chunk that arrives. The engine is at its slowest here, while the
      // browser still compiles it, so all of the reserve has to be ready by then.
      const reserve = Array.from({ length: CHUNKS }, () => this.#fill(newChunk()));
      for (const chunk of reserve) this.#send(chunk);
      this.#report();
    });
  }

  /** Does what the page asks for. Rejects with the reason if that is refused. */
  async answer(request: PageRequest): Promise<FinishedFile[]> {
    switch (request.type) {
      case 'command':
        this.#session.execute(request.command);
        // The next block may already fail because of it.
        this.#recipe = this.#session.replayAhead();
        this.#report();
        return [];
      case 'save':
        return this.#saver.save(request.stretch);
      case 'cancelSaving':
        this.#saver.cancel();
        return [];
      case 'replay':
        return [replayFile(this.#session.replay())];
      case 'record':
        if (request.action === 'stop') return this.#recorder.stop();
        await this.#recorder[request.action]();
        return [];
    }
  }

  #fill(chunk: Float32Array<ArrayBuffer>): Float32Array<ArrayBuffer> {
    this.#session.render(chunk);
    this.#time = this.#session.time;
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
    // Playback may have moved to another branch, or settled there.
    if (updates.some((update) => update !== 'seekFailed' && 'moved' in update)) {
      this.#recipe = this.#session.replayAhead();
    }
    if (updates.length > 0) this.#post({ type: 'updates', updates });
    this.#keepWorking();
  }

  get #hasWork(): boolean {
    return this.#session.hasWork() || this.#saver.hasWork;
  }

  #keepWorking(): void {
    if (this.#working || !this.#hasWork) return;
    this.#working = true;
    runInBackground(() => {
      this.#working = this.#guard(() => this.#work()) ?? false;
      return this.#working;
    });
  }

  /** Does one step of background work, for a seek first. Returns whether there is more. */
  #work(): boolean {
    if (!this.#session.hasWork()) {
      this.#saver.work();
      return this.#hasWork;
    }
    const work = this.#session.work();
    if (work === 'moved') {
      this.#send(Array.from({ length: CHUNKS }, () => this.#fill(newChunk())));
    } else if (typeof work === 'object') {
      void this.#load(work.load);
    }
    this.#report();
    return this.#hasWork;
  }

  async #load(id: number): Promise<void> {
    const snapshot = await this.#readSnapshot(id);
    this.#guard(() => {
      this.#session.supply(id, snapshot);
      this.#report();
    });
  }

  /** Reads a snapshot from storage. Resolves with nothing if there is none. */
  async #readSnapshot(id: number): Promise<Uint8Array | undefined> {
    let snapshot: Uint8Array | undefined;
    try {
      snapshot = await this.#storage?.readSnapshot(id);
    } catch (error) {
      console.error('Cannot read snapshot', id, error);
    }
    if (!snapshot) console.warn('Snapshot', id, 'is missing');
    return snapshot;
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
      // What follows a failure comes from it.
      if (this.#hasFailed) return undefined;
      this.#hasFailed = true;
      fail(error, failureReport(this.#recipe, this.#time, reasonOf(error)), this.#post);
      this.#recorder.breakOff(new Error('the recording ended with the sound', { cause: error }));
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
  let scene: string | undefined;
  try {
    const saved = await storage?.read();
    settings = saved?.settings ?? [];
    scene = saved?.scene;
    if (saved?.build === build) {
      if (!saved.snapshot) throw new Error('its last snapshot is missing');
      return [LiveSession.open(saved.history, saved.snapshot), 'continued'];
    }
  } catch (error) {
    console.error('The saved timeline cannot be continued', error);
  }
  const session = new LiveSession(seed, settings, storage !== undefined, scene);
  return [session, settings.length > 0 ? 'settingsKept' : 'new'];
}

function newChunk(): Float32Array<ArrayBuffer> {
  return new Float32Array(2 * CHUNK_FRAMES);
}

function tellNotSaving(error: unknown, post: (message: SessionMessage) => void): void {
  console.warn('The timeline is not saved', error);
  post({ type: 'notSaving', reason: reasonOf(error) });
}

function fail(
  error: unknown,
  report: FinishedFile | undefined,
  post: (message: SessionMessage) => void,
): void {
  console.error('The session failed', error);
  post({ type: 'failed', reason: reasonOf(error), report });
}

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
