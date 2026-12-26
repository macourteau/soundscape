/**
 * `npm run listen -- SESSION.json`: builds the engines that a session names, tries every version,
 * and serves the page that plays them, on this computer only or, with `--lan`, to the local network.
 */
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
} from 'node:fs';
import { networkInterfaces } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

import react from '@vitejs/plugin-react';
import { build, preview, type Plugin } from 'vite';

import { rehearse, type EngineModule } from './engine.ts';
import {
  parseSession,
  WORKING_TREE,
  type ServedBlock,
  type ServedSession,
  type Session,
} from './session.ts';

const ROOT = resolve(import.meta.dirname, '../..');
/** Everything that this makes. Git ignores it, and it can be deleted at any time. */
const CACHE = join(ROOT, 'target/listen');
const ENGINES = join(CACHE, 'engines');
const PAGE = join(CACHE, 'page');

/** Where `cargo xtask wasm` puts what it builds, in every checkout. */
const BUILT = 'web/audio/wasm';

const USUAL_PORT = 47840;

const USAGE = `Usage: npm run listen -- SESSION.json [--port ${USUAL_PORT}] [--lan] [--no-open]`;

async function main(): Promise<void> {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      port: { type: 'string', default: String(USUAL_PORT) },
      lan: { type: 'boolean', default: false },
      'no-open': { type: 'boolean', default: false },
    },
  });
  const [path] = positionals;
  if (path === undefined || positionals.length > 1) throw new Error(USAGE);
  // npm runs scripts in the folder of the package. Paths count from where it was called.
  const file = resolve(process.env.INIT_CWD ?? '.', path);
  const session = readSession(file);
  const engines = buildEngines(session);
  await rehearseAll(session, engines);
  const served = JSON.stringify(serve(session, engines));

  const common = { configFile: false, root: import.meta.dirname, logLevel: 'warn' } as const;
  await build({
    ...common,
    plugins: [react()],
    worker: { format: 'es' },
    build: { outDir: PAGE, emptyOutDir: true },
  });
  const server = await preview({
    ...common,
    plugins: [sessionFiles(served)],
    build: { outDir: PAGE },
    preview: {
      host: values.lan ? '0.0.0.0' : '127.0.0.1',
      // Browsers share memory between threads only on this computer or over HTTPS.
      ...(values.lan && { https: certificate() }),
      port: Number(values.port),
      // Answers belong to the address, port included.
      strictPort: true,
      open: !values['no-open'],
    },
  });
  const { local = [], network = [] } = server.resolvedUrls ?? {};
  const pages = values.lan ? network : local;
  console.log(`Listening session "${session.title}": ${pages.join(' or ')}`);
}

/**
 * A certificate for the addresses of this computer, signed by itself. It is kept, because a browser
 * asks again for every other one.
 */
function certificate(): { key: Buffer; cert: Buffer } {
  const addresses = Object.values(networkInterfaces())
    .flatMap((addresses = []) => addresses)
    .filter(({ family }) => family === 'IPv4')
    .map(({ address }) => `IP:${address}`)
    .sort();
  const names = ['DNS:localhost', ...addresses].join(',');
  const folder = join(CACHE, 'certificates');
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  const name = createHash('sha256').update(names).digest('hex').slice(0, 16);
  const [key, cert] = [join(folder, `${name}.key`), join(folder, `${name}.crt`)];
  const lastsAnotherDay = ['x509', '-checkend', '86400', '-noout', '-in', cert];
  if (spawnSync('openssl', lastsAnotherDay).status !== 0) {
    const options = ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '365'];
    const content = [
      '-subj',
      '/CN=Soundscape listening tool',
      '-addext',
      `subjectAltName=${names}`,
    ];
    execFileSync('openssl', [...options, ...content, '-keyout', key, '-out', cert], {
      stdio: 'pipe',
    });
  }
  return { key: readFileSync(key), cert: readFileSync(cert) };
}

function readSession(file: string): Session {
  try {
    return parseSession(JSON.parse(readFileSync(file, 'utf8')));
  } catch (error) {
    throw new Error(`Cannot use ${file}. ${messageOf(error)}`, { cause: error });
  }
}

/** Builds every engine of the session. Returns the folder of each, by the name of its build. */
function buildEngines(session: Session): Map<string, string> {
  mkdirSync(ENGINES, { recursive: true });
  const names = new Set(
    session.blocks.flatMap((block) => block.versions.map(({ build }) => build)),
  );
  return new Map(
    Array.from(names, (name) => [
      name,
      name === WORKING_TREE ? buildCheckout() : buildCommit(name),
    ]),
  );
}

/** Builds the checkout as it is. Its engine is named after its content, for want of a commit. */
function buildCheckout(): string {
  run('cargo', ['xtask', 'wasm'], ROOT);
  const built = join(ROOT, BUILT);
  const code = readFileSync(join(built, 'soundscape_wasm_bg.wasm'));
  const engine = `${WORKING_TREE}-${createHash('sha256').update(code).digest('hex').slice(0, 16)}`;
  keepEngine(built, engine);
  return engine;
}

/** Builds a commit with its own build task, unless that was done before. */
function buildCommit(name: string): string {
  const commit = commitOf(name);
  if (existsSync(join(ENGINES, commit))) return commit;
  console.log(`Building the engine of ${name} (${commit.slice(0, 7)})`);

  // One folder for all commits, so that cargo compiles the libraries only once.
  const source = join(CACHE, 'source');
  mkdirSync(source, { recursive: true });
  for (const entry of readdirSync(source)) {
    if (entry !== 'target') rmSync(join(source, entry), { recursive: true });
  }
  const files = execFileSync('git', ['archive', commit], { cwd: ROOT, maxBuffer: 2 ** 30 });
  // Files get the present as their date (-m). By their own, cargo could take them for unchanged.
  const unpacked = spawnSync('tar', ['-xmf', '-', '-C', source], { input: files });
  if (unpacked.status !== 0) throw new Error(`cannot unpack ${name}: ${String(unpacked.stderr)}`);
  rmSync(join(source, BUILT), { recursive: true, force: true });
  run('cargo', ['xtask', 'wasm'], source);
  keepEngine(join(source, BUILT), commit);
  return commit;
}

function commitOf(name: string): string {
  const revision = ['rev-parse', '--verify', '--quiet', '--end-of-options', `${name}^{commit}`];
  const { status, stdout } = spawnSync('git', revision, { cwd: ROOT, encoding: 'utf8' });
  if (status !== 0) throw new Error(`There is no branch, tag or commit ${name} in this repository`);
  return stdout.trim();
}

/** Copies an engine to where the page finds it, all of it or nothing. */
function keepEngine(from: string, engine: string): void {
  const to = join(ENGINES, engine);
  if (existsSync(to)) return;
  const partial = `${to}.partial`;
  rmSync(partial, { recursive: true, force: true });
  cpSync(from, partial, { recursive: true });
  renameSync(partial, to);
}

function run(command: string, options: string[], folder: string): void {
  // Another target folder would hold the build task of another checkout, which builds that one.
  const env = { ...process.env };
  delete env.CARGO_TARGET_DIR;
  const { status, error } = spawnSync(command, options, { cwd: folder, env, stdio: 'inherit' });
  if (error) throw error;
  if (status !== 0) throw new Error(`\`${command} ${options.join(' ')}\` failed in ${folder}`);
}

/** Plays the very beginning of every version, so that a mistake shows before the page opens. */
async function rehearseAll({ blocks }: Session, engines: Map<string, string>): Promise<void> {
  const loaded = new Map<string, EngineModule>();
  for (const [name, engine] of engines) {
    const folder = join(ENGINES, engine);
    const url = pathToFileURL(join(folder, 'soundscape_wasm.js')).href;
    const module = (await import(url)) as EngineModule;
    module.initSync({ module: readFileSync(join(folder, 'soundscape_wasm_bg.wasm')) });
    loaded.set(name, module);
  }
  const problems: string[] = [];
  for (const block of blocks) {
    for (const version of block.versions) {
      const engine = loaded.get(version.build);
      if (!engine) continue;
      try {
        rehearse(engine, version);
      } catch (error) {
        const name = `version ${version.id} of block ${block.id}`;
        problems.push(`The build ${version.build} cannot play ${name}: ${messageOf(error)}`);
      }
    }
  }
  if (problems.length > 0) throw new Error(problems.join('\n'));
}

function serve(session: Session, engines: Map<string, string>): ServedSession {
  const blocks = session.blocks.map((block): ServedBlock => {
    const versions = block.versions.map((version) => {
      return { ...version, engine: engines.get(version.build) ?? '' };
    });
    const { element, matchLoudness, hiddenPair } = block;
    // What the listener hears, without titles and names.
    const heard = versions.map(({ id, engine, scene, seed, start, steps }) => {
      return { id, engine, scene, seed, start, steps };
    });
    const digest = createHash('sha256')
      .update(JSON.stringify({ element, matchLoudness, hiddenPair, heard }))
      .digest('hex')
      .slice(0, 16);
    return { ...block, versions, digest };
  });
  return { ...session, blocks };
}

/** Serves the session and the engines beside the page. */
function sessionFiles(session: string): Plugin {
  const engines = /^\/engines\/([\w-]+\/soundscape_wasm(?:\.js|_bg\.wasm))$/;
  return {
    name: 'session-files',
    configurePreviewServer({ middlewares }) {
      middlewares.use((request, response, next) => {
        // The page shares memory between threads, which browsers only allow with these. Vite's own
        // option leaves them out where a file has not changed, and Safari then refuses it.
        response.setHeader('Cross-Origin-Opener-Policy', 'same-origin');
        response.setHeader('Cross-Origin-Embedder-Policy', 'require-corp');
        const [path = ''] = (request.url ?? '').split('?');
        const engine = engines.exec(path)?.[1];
        const file = engine && join(ENGINES, engine);
        if (path === '/session.json') {
          response.setHeader('Content-Type', 'application/json');
          response.end(session);
        } else if (file && existsSync(file)) {
          response.setHeader(
            'Content-Type',
            file.endsWith('.js') ? 'text/javascript' : 'application/wasm',
          );
          response.end(readFileSync(file));
        } else next();
      });
    },
  };
}

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

main().catch((error: unknown) => {
  console.error(messageOf(error));
  process.exitCode = 1;
});
