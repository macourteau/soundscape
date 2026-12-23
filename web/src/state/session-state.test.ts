import { expect, test } from 'vitest';
import { CONTROLS } from '../testing/fakes';
import { allChanges } from './controls';
import { follow, type News, SILENCE, wish } from './session-state';

const STARTED = follow(SILENCE, { controls: allChanges(CONTROLS) });

test('the first controls set every value, later ones only what changed', () => {
  expect(STARTED.controls).toEqual(CONTROLS);

  const next = follow(STARTED, { controls: [{ reverb: 10 }] });
  expect(next.controls).toEqual({ ...CONTROLS, reverb: 10 });
});

test('a change shows at once, and stays when the session confirms it', () => {
  const wished = wish(STARTED, 1, { reverb: 10 });
  expect(wished.controls?.reverb).toBe(10);

  const confirmed = [{ controls: [{ reverb: 10 }] }, { answered: 1 }].reduce<typeof wished>(
    follow,
    wished,
  );
  expect(confirmed.controls?.reverb).toBe(10);
  expect(confirmed.wishes).toEqual({});
});

test('a refused change goes back to what the session has', () => {
  const refused = follow(wish(STARTED, 1, { reverb: 10 }), { answered: 1 });

  expect(refused.controls).toEqual(CONTROLS);
});

test('the answer to an earlier step of a slider does not pull it back', () => {
  const dragged = wish(wish(STARTED, 1, { reverb: 10 }), 2, { reverb: 20 });
  const news: News[] = [{ controls: [{ reverb: 10 }] }, { answered: 1 }];

  expect(news.reduce(follow, dragged).controls?.reverb).toBe(20);
});

test('levels of two elements are separate controls', () => {
  const level = (element: 'bells' | 'leads', high: number) => ({
    level: { element, range: { low: 0, high } },
  });
  const wished = wish(wish(STARTED, 1, level('bells', 1)), 2, level('leads', 2));

  expect(wished.controls?.level.bells.high).toBe(1);
  expect(wished.controls?.level.leads.high).toBe(2);
});

test('a seek and an offer end when the session says so', () => {
  const seek = { target: 5, asking: true, percent: 0 };
  const offer = { origin: 9, choices: true };
  const asked = follow(follow(STARTED, { seek }), { offer });
  expect(asked).toMatchObject({ seek, offer });

  expect(follow(asked, { seek: undefined }).seek).toBeUndefined();
  expect(follow(asked, 'seekFailed').seek).toBeUndefined();
  expect(follow(asked, { offer: undefined }).offer).toBeUndefined();
});
