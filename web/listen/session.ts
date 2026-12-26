import type { Command, ControlChange, InstrumentId, SoundElement } from '../audio/messages.ts';
import { QUANTA_PER_SECOND } from './time.ts';

/** The most versions of a block, because there are letters and keys for as many. */
export const MOST_VERSIONS = 8;

/** The build of the checkout itself, with changes that are not committed. */
export const WORKING_TREE = 'working-tree';

export const VIEWS = ['mix', 'alone'] as const;
export type View = (typeof VIEWS)[number];

/** Something that the engine is told, and when. */
export interface Step {
  /** The quantum that begins with it, from the start of the timeline. */
  at: number;
  command: Command;
}

/** One way to play a block. */
export interface Version {
  id: string;
  /** What it is called once the key is shown. */
  name: string;
  /** A branch, a tag, a commit or `working-tree`. */
  build: string;
  /** As the engine spells it. */
  scene: string;
  seed: number;
  /** The quantum of the timeline that the block starts with. */
  start: number;
  /** In the order in which they happen. */
  steps: Step[];
}

/** Versions to compare. */
export interface Block {
  id: string;
  title: string;
  /** What to listen for. */
  listen: string;
  /** The element that can be heard alone, if there is one. */
  element: SoundElement | undefined;
  /** How the block is heard at first. */
  view: View;
  matchLoudness: boolean;
  /** Whether one version is there twice, under two letters. */
  hiddenPair: boolean;
  versions: Version[];
}

export interface Session {
  title: string;
  intro: string;
  blocks: Block[];
}

/** A session as the page receives it. */
export interface ServedSession extends Omit<Session, 'blocks'> {
  blocks: ServedBlock[];
}

export interface ServedBlock extends Omit<Block, 'versions'> {
  versions: ServedVersion[];
  /** Changes with everything that is heard in the block. Answers belong to it. */
  digest: string;
}

export interface ServedVersion extends Version {
  /** Names the folder of its engine: a commit, or a digest of what the checkout builds. */
  engine: string;
}

const ELEMENTS: readonly string[] = [
  'noise',
  'tunedNoise',
  'drone',
  'pads',
  'bass',
  'bells',
  'leads',
  'percussion',
] satisfies SoundElement[];

const BUTTONS: readonly string[] = [
  'cancelSceneChange',
  'stayLikeThis',
  'moveOn',
] satisfies Command[];

/** What a version can say for itself and a block for all of its versions. */
const SOUND_FIELDS = ['build', 'scene', 'seed', 'start', 'changes'];
const SESSION_FIELDS = ['title', 'intro', 'blocks'];
const BLOCK_FIELDS = [
  ...['id', 'title', 'listen', 'element', 'view', 'matchLoudness', 'hiddenPair', 'versions'],
  ...SOUND_FIELDS,
];
const VERSION_FIELDS = ['id', 'name', 'instrument', ...SOUND_FIELDS];

/**
 * Reads the JSON that describes a session. Throws what is wrong with it, and where. Whether the
 * engine takes the changes is only known once it plays them.
 */
export function parseSession(json: unknown): Session {
  const session = new Fields(json, 'the session', SESSION_FIELDS);
  const blocks = session.list('blocks').map((block, index) => parseBlock(block, index));
  if (blocks.length === 0) session.fail('needs at least one block');
  refuseRepeats(blocks, 'blocks');
  return { title: session.text('title'), intro: session.text('intro', ''), blocks };
}

function parseBlock(json: unknown, index: number): Block {
  const fields = new Fields(json, `block ${index + 1}`, BLOCK_FIELDS);
  const id = fields.text('id');
  fields.where = `block ${id}`;
  const element = fields.has('element') ? fields.oneOf('element', ELEMENTS) : undefined;
  const hiddenPair = fields.flag('hiddenPair', false);
  const versions = fields.list('versions').map((version, index) => {
    return parseVersion(version, index, fields, element as SoundElement | undefined);
  });
  const most = MOST_VERSIONS - Number(hiddenPair);
  if (versions.length === 0) fields.fail('needs at least one version');
  if (versions.length > most) {
    fields.fail(`has ${versions.length} versions, and there is room for ${most}`);
  }
  refuseRepeats(versions, `versions of ${fields.where}`);
  const view = fields.oneOf('view', VIEWS, 'mix') as View;
  if (view === 'alone' && !element) fields.fail('needs an `element` to be heard alone');
  return {
    id,
    title: fields.text('title'),
    listen: fields.text('listen', ''),
    element: element as SoundElement | undefined,
    view,
    matchLoudness: fields.flag('matchLoudness', true),
    hiddenPair,
    versions,
  };
}

function parseVersion(
  json: unknown,
  index: number,
  block: Fields,
  element: SoundElement | undefined,
): Version {
  const own = new Fields(json, `version ${index + 1} of ${block.where}`, VERSION_FIELDS);
  const id = own.text('id');
  own.where = `version ${id} of ${block.where}`;
  const from = (name: string) => (own.has(name) ? own : block);
  const seed = from('seed').number('seed', 1);
  if (!Number.isInteger(seed) || seed < 0 || seed >= 2 ** 32) {
    own.fail('needs a whole number from 0 to 4294967295 as `seed`');
  }
  const scene = from('scene').text('scene', 'everyday');
  const steps = [...parseChanges(block), ...parseChanges(own)];
  const changesScene = ({ command }: Step) =>
    typeof command === 'object' && 'changeScene' in command;
  if (element && steps.some(changesScene)) {
    own.fail('changes the scene, which would bring back the elements that are silent in `alone`');
  }
  if (own.has('instrument')) {
    if (!element) {
      return own.fail('has an `instrument`, and the block does not say of which `element`');
    }
    // Whether the build has this instrument, the engine says.
    const allowed = [own.text('instrument') as InstrumentId];
    steps.push({ at: 0, command: { setControl: { instruments: { element, allowed } } } });
  }
  return {
    id,
    name: own.text('name', id),
    build: from('build').text('build'),
    scene: engineSpelling(scene),
    seed,
    start: Math.round(from('start').time('start', '0') * QUANTA_PER_SECOND),
    steps: steps.sort((a, b) => a.at - b.at),
  };
}

/** The format that the command line reads with `--changes`. */
function parseChanges(owner: Fields): Step[] {
  if (!owner.has('changes')) return [];
  return owner.list('changes').map((json, index) => {
    const where = `change ${index + 1} of ${owner.where}`;
    const change = new Fields(json, where, ['at', 'set', 'scene', 'press']);
    // Like the command line: with the first block of samples that starts at this time or later.
    const at = Math.ceil(change.time('at', '0') * QUANTA_PER_SECOND);
    if (['set', 'scene', 'press'].filter((name) => change.has(name)).length !== 1) {
      change.fail('needs one of `set`, `scene` and `press`');
    }
    if (change.has('set'))
      return { at, command: { setControl: change.get('set') as ControlChange } };
    if (change.has('scene')) {
      return { at, command: { changeScene: { name: engineSpelling(change.text('scene')) } } };
    }
    return { at, command: change.oneOf('press', BUTTONS) as Command };
  });
}

/** Scenes are written as on the command line, `everyday`. The engine says `Everyday`. */
function engineSpelling(scene: string): string {
  return scene.charAt(0).toUpperCase() + scene.slice(1);
}

function refuseRepeats(items: { id: string }[], what: string): void {
  const repeated = items.find(({ id }, index) => items.findIndex((item) => item.id === id) < index);
  if (repeated) throw new Error(`Two ${what} have the id ${repeated.id}`);
}

/** The fields of an object that somebody wrote. */
class Fields {
  readonly #fields: Record<string, unknown>;
  /** Says in messages which object it is. */
  where: string;

  constructor(json: unknown, where: string, known: string[]) {
    this.where = where;
    if (typeof json !== 'object' || json === null || Array.isArray(json)) {
      this.fail('is not an object');
    }
    this.#fields = json as Record<string, unknown>;
    const unknown = Object.keys(json).find((name) => !known.includes(name));
    if (unknown !== undefined) this.fail(`has an unknown field \`${unknown}\``);
  }

  fail(problem: string): never {
    throw new Error(`${this.where.charAt(0).toUpperCase()}${this.where.slice(1)} ${problem}`);
  }

  has(name: string): boolean {
    return this.#fields[name] !== undefined;
  }

  get(name: string): unknown {
    return this.#fields[name];
  }

  text(name: string, usual?: string): string {
    const value = this.#fields[name] ?? usual;
    if (typeof value !== 'string' || (value === '' && usual === undefined)) {
      this.fail(`needs a text as \`${name}\``);
    }
    return value;
  }

  number(name: string, usual: number): number {
    const value = this.#fields[name] ?? usual;
    if (typeof value !== 'number') this.fail(`needs a number as \`${name}\``);
    return value;
  }

  flag(name: string, usual: boolean): boolean {
    const value = this.#fields[name] ?? usual;
    if (typeof value !== 'boolean') this.fail(`needs true or false as \`${name}\``);
    return value;
  }

  list(name: string): unknown[] {
    const value = this.#fields[name];
    if (!Array.isArray(value)) this.fail(`needs a list as \`${name}\``);
    return value as unknown[];
  }

  oneOf(name: string, choices: readonly string[], usual?: string): string {
    const value = this.text(name, usual);
    if (!choices.includes(value)) this.fail(`needs one of ${choices.join(', ')} as \`${name}\``);
    return value;
  }

  /** A time as on the command line, `1:02:03`, `2:03` or `3.5`, in seconds. */
  time(name: string, usual: string): number {
    const text = this.text(name, usual);
    if (!/^(\d+:){0,2}\d+(\.\d+)?$/.test(text)) {
      this.fail(`needs a time such as 1:02:03, 2:03 or 3.5 as \`${name}\``);
    }
    const parts = text.split(':').map(Number);
    if (parts.slice(1).some((part) => part >= 60)) {
      this.fail(`needs less than 60 minutes and seconds in \`${name}\``);
    }
    return parts.reduce((sum, part) => sum * 60 + part, 0);
  }
}
