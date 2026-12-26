import { beforeEach, describe, expect, test } from 'vitest';

import {
  answer,
  exportJson,
  exportText,
  labelsOf,
  loadAnswers,
  newAnswers,
  saveAnswers,
  startOver,
  versionOf,
  type AnswerStorage,
} from './answers.ts';
import { parseSession, type ServedBlock, type ServedSession } from './session.ts';

/** A session as the page receives it. */
function served(hiddenPair = false): ServedSession {
  const versions = ['round', 'sub', 'velvet'].map((id) => ({
    id,
    name: `The ${id}`,
    build: 'main',
  }));
  const blocks = [
    { id: 'bass', title: '1. Basses', hiddenPair, versions },
    { id: 'other', title: '2. Others', versions },
  ];
  const session = parseSession({ title: 'Test', blocks });
  return {
    ...session,
    blocks: session.blocks.map((block) => ({
      ...block,
      digest: '0123',
      versions: block.versions.map((version) => ({ ...version, engine: 'abc' })),
    })),
  };
}

function firstOf({ blocks }: ServedSession): ServedBlock {
  const [block] = blocks;
  if (!block) throw new Error('no block');
  return block;
}

let storage: AnswerStorage;
beforeEach(() => {
  const items = new Map<string, string>();
  storage = {
    getItem: (name) => items.get(name) ?? null,
    setItem: (name, value) => void items.set(name, value),
  };
});

describe('labels', () => {
  test('stand for all versions, in every order', () => {
    const block = firstOf(served());
    const orders = new Set(Array.from({ length: 300 }, () => newAnswers(block).key.join()));
    expect(orders.size).toBe(6);
    for (const order of orders) {
      expect(order.split(',').sort()).toEqual(['round', 'sub', 'velvet']);
    }
  });

  test('a hidden pair is any version twice, under any two labels', () => {
    const block = firstOf(served(true));
    const all = Array.from({ length: 1000 }, () => newAnswers(block));
    const pairs = all.map(({ key }) => {
      const first = key.findIndex(
        (id, index) => key.indexOf(id) !== key.lastIndexOf(id) && index >= 0,
      );
      return `${key[first]} ${first} ${key.lastIndexOf(key[first] ?? '')}`;
    });
    expect(all.every(({ key }) => key.length === 4 && new Set(key).size === 3)).toBe(true);
    // Three versions, and six ways to choose two of four labels.
    expect(new Set(pairs).size).toBe(18);
  });
});

test('answers and labels survive a reload', () => {
  const block = firstOf(served());
  const first = loadAnswers(storage, block);
  expect(loadAnswers(storage, block)).toEqual(first);
  const said = answer(first, { verdicts: { 2: 'yes' }, remarks: { 2: 'warm' }, preferred: '2' });
  saveAnswers(storage, block, said);
  expect(loadAnswers(storage, block)).toEqual(said);
  // What sounds different is another question.
  expect(loadAnswers(storage, { ...block, digest: '4567' }).verdicts).toEqual({});
  expect(startOver(storage, block).verdicts).toEqual({});
  expect(loadAnswers(storage, block).verdicts).toEqual({});
});

test('the JSON tells what each label was and how to hear it again', () => {
  const session = served();
  const answers = session.blocks.map((block) => ({
    ...newAnswers(block),
    key: ['velvet', 'round', 'sub'],
  }));
  if (answers[0])
    answers[0] = answer(answers[0], { verdicts: { 1: 'no' }, remarks: { 1: 'dull' } });
  const { blocks } = JSON.parse(exportJson(session, answers)) as {
    blocks: { versions: object[] }[];
  };
  expect(blocks[0]?.versions[0]).toEqual({
    label: '1',
    verdict: 'no',
    remark: 'dull',
    ...firstOf(session).versions[2],
  });
  expect(blocks[0]?.versions).toHaveLength(3);
});

test('the text can be read without learning the key, and decoded', () => {
  const session = served();
  expect(
    exportText(
      session,
      session.blocks.map((block) => newAnswers(block)),
    ),
  ).toBe('');
  const answers = session.blocks.map((block) => ({
    ...newAnswers(block),
    key: ['velvet', 'round', 'sub'],
  }));
  if (answers[0]) {
    answers[0] = answer(answers[0], {
      verdicts: { 1: 'yes', 3: 'no' },
      remarks: { 3: 'très grave' },
      preferred: '1',
      remark: 'All fine',
    });
  }
  const [title, line, key, ...rest] = exportText(session, answers).split('\n');
  expect(title).toBe('Test');
  expect(line).toBe('1. Basses [bass]: 1 yes, 2 -, 3 no (très grave). Prefers 1. All fine');
  expect(rest).toEqual([]);
  const encoded = /: ([A-Za-z0-9+/=]+)$/.exec(key ?? '')?.[1] ?? '';
  expect(Buffer.from(encoded, 'base64').toString()).toBe(
    'bass: 1=velvet 2=round 3=sub\nother: 1=velvet 2=round 3=sub',
  );
});

test('answers that were changed after the key was shown say so', () => {
  const block = firstOf(served());
  const blind = answer(newAnswers(block), { preferred: '1' });
  expect(blind.changedAfterReveal).toBe(false);
  const revealed = { ...blind, revealed: true };
  expect(answer(revealed, { preferred: '2' }).changedAfterReveal).toBe(true);
});

test('a label leads to its version', () => {
  const block = firstOf(served());
  const answers = { ...newAnswers(block), key: ['velvet', 'round', 'velvet', 'sub'] };
  expect(labelsOf(answers).map((label) => versionOf(block, answers, label))).toEqual([
    2, 0, 2, 1,
  ]);
});
