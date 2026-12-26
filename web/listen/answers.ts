import type { ServedBlock, ServedSession } from './session.ts';

export const VERDICTS = ['yes', 'unsure', 'no'] as const;
export type Verdict = (typeof VERDICTS)[number];

export const LETTERS = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'] as const;
export type Letter = (typeof LETTERS)[number];

/** What the listener said about a block. */
export interface Answers {
  /** The id of the version behind each letter, in the order of the letters. A pair is there twice. */
  key: string[];
  verdicts: Partial<Record<Letter, Verdict | undefined>>;
  remarks: Partial<Record<Letter, string>>;
  /** The version that the listener likes best. */
  preferred: Letter | undefined;
  /** About the block as a whole. */
  remark: string;
  /** Whether the key was shown. */
  revealed: boolean;
  /** Whether something was answered after that, when the listener knew which version was which. */
  changedAfterReveal: boolean;
}

/** Where answers are kept. The browser's `localStorage` is one. */
export type AnswerStorage = Pick<Storage, 'getItem' | 'setItem'>;

/** Answers without anything said, with letters in a new order. `random` gives numbers from 0 to 1. */
export function newAnswers(block: ServedBlock, random: () => number = Math.random): Answers {
  const key = block.versions.map(({ id }) => id);
  const pick = (count: number) => Math.min(count - 1, Math.floor(random() * count));
  const twin = key[pick(key.length)];
  if (block.hiddenPair && twin !== undefined) key.push(twin);
  for (let left = key.length; left > 1; left--) {
    const [picked = ''] = key.splice(pick(left), 1);
    key.push(picked);
  }
  return {
    key,
    verdicts: {},
    remarks: {},
    preferred: undefined,
    remark: '',
    revealed: false,
    changedAfterReveal: false,
  };
}

/** The letters of a block, in order. */
export function lettersOf({ key }: Answers): Letter[] {
  return LETTERS.slice(0, key.length);
}

/** Which version of the block a letter stands for. */
export function versionOf(block: ServedBlock, answers: Answers, letter: Letter): number {
  const id = answers.key[LETTERS.indexOf(letter)];
  return Math.max(
    0,
    block.versions.findIndex((version) => version.id === id),
  );
}

/** Changes answers, and remembers whether the listener knew the key. */
export function answer(
  answers: Answers,
  change: Partial<Pick<Answers, 'verdicts' | 'remarks' | 'preferred' | 'remark'>>,
): Answers {
  return { ...answers, ...change, changedAfterReveal: answers.revealed };
}

/** Answers belong to the digest, so a block whose sound has changed is asked about anew. */
function storageName({ id, digest }: ServedBlock): string {
  return `listening ${id} ${digest}`;
}

export function saveAnswers(storage: AnswerStorage, block: ServedBlock, answers: Answers): void {
  storage.setItem(storageName(block), JSON.stringify(answers));
}

/** What was answered before a reload, or new answers, which are kept at once with their letters. */
export function loadAnswers(storage: AnswerStorage, block: ServedBlock): Answers {
  const saved = storage.getItem(storageName(block));
  return saved === null ? startOver(storage, block) : (JSON.parse(saved) as Answers);
}

/** Forgets what was answered, and gives the versions new letters. */
export function startOver(storage: AnswerStorage, block: ServedBlock): Answers {
  const answers = newAnswers(block);
  saveAnswers(storage, block, answers);
  return answers;
}

/** Everything that was said, with the key and what it takes to hear each version again. */
export function exportJson(session: ServedSession, answers: Answers[]): string {
  const blocks = session.blocks.map((block, index) => {
    const said = answers[index] ?? newAnswers(block);
    return {
      id: block.id,
      title: block.title,
      element: block.element,
      matchLoudness: block.matchLoudness,
      hiddenPair: block.hiddenPair,
      preferred: said.preferred,
      remark: said.remark,
      revealed: said.revealed,
      changedAfterReveal: said.changedAfterReveal,
      versions: lettersOf(said).map((letter) => ({
        letter,
        verdict: said.verdicts[letter],
        remark: said.remarks[letter],
        ...block.versions[versionOf(block, said, letter)],
      })),
    };
  });
  return `${JSON.stringify({ title: session.title, blocks }, null, 2)}\n`;
}

/**
 * The same to be read and pasted. The key of a block that was not shown is encoded, so that the
 * listener does not read it by accident.
 */
export function exportText(session: ServedSession, answers: Answers[]): string {
  const lines = session.blocks.flatMap((block, index) => {
    const said = answers[index];
    return said && hasAnswers(said) ? [describe(block, said)] : [];
  });
  if (lines.length === 0) return '';
  const key = session.blocks.map((block, index) => `${block.id}: ${keyText(answers[index])}`);
  const encoded = btoa(String.fromCharCode(...new TextEncoder().encode(key.join('\n'))));
  return [session.title, ...lines, `Key (base64, gives the versions away): ${encoded}`].join('\n');
}

export function hasAnswers({ verdicts, remarks, preferred, remark }: Answers): boolean {
  return Boolean(
    Object.values(verdicts).some(Boolean) ||
    Object.values(remarks).some(Boolean) ||
    preferred !== undefined ||
    remark,
  );
}

function describe(block: ServedBlock, said: Answers): string {
  const versions = lettersOf(said).map((letter) => {
    const remark = said.remarks[letter];
    return `${letter} ${said.verdicts[letter] ?? '-'}${remark ? ` (${remark})` : ''}`;
  });
  const parts = [`${block.title} [${block.id}]: ${versions.join(', ')}`];
  if (said.preferred) parts.push(`Prefers ${said.preferred}`);
  if (said.remark) parts.push(said.remark);
  if (said.changedAfterReveal) parts.push('(changed after the key was shown)');
  return parts.join('. ');
}

function keyText(said: Answers | undefined): string {
  if (!said) return '-';
  return lettersOf(said)
    .map((letter, index) => `${letter}=${said.key[index]}`)
    .join(' ');
}
