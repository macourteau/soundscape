import { expect, test } from 'vitest';
import { at, change, harmony, logged, noteOff, noteOn } from '../testing/fakes';
import { allEvents, followTimeline, type KnownTimeline, NOTHING_YET } from './timeline';

function after(...updates: Parameters<typeof followTimeline>[1][]): KnownTimeline {
  return updates.reduce(followTimeline, NOTHING_YET);
}

const LEVELS = [0, 0, 0, 0, 0, 0, 0, 0];

test('what happens is added at the end', () => {
  const timeline = after(
    { event: noteOn(1, 1) },
    { change: logged(2, { echo: 5 }) },
    { levels: { time: at(3), levels: LEVELS } },
  );

  expect(timeline.events).toEqual([noteOn(1, 1)]);
  expect(timeline.changes).toEqual([change(2, { echo: 5 })]);
  expect(timeline.levels).toEqual([{ time: at(3), levels: LEVELS }]);
  expect(timeline.end).toBe(at(3));
});

test('a planned note is not there twice once it has happened', () => {
  const planned = { planned: { from: 0, events: [noteOn(1, 1), noteOn(2, 2)] } };
  const timeline = after(planned, { event: noteOn(1, 1) });

  expect(allEvents(timeline)).toEqual([noteOn(1, 1), noteOn(2, 2)]);
});

test('a plan replaces what was planned after its start', () => {
  const timeline = after(
    { planned: { from: 0, events: [noteOn(1, 1), noteOn(5, 2)] } },
    { planned: { from: at(5), events: [noteOn(6, 3)] } },
  );

  expect(timeline.planned).toEqual([noteOn(1, 1), noteOn(6, 3)]);
});

test('a cut drops everything from its moment on', () => {
  const timeline = after(
    { event: noteOn(1, 1) },
    { change: logged(2, { echo: 5 }) },
    { sceneMark: { time: at(2), name: 'Still' } },
    { event: noteOn(4, 2) },
    { change: logged(5, { echo: 6 }) },
    { sceneMark: { time: at(5), name: 'Deep' } },
    { levels: { time: at(5), levels: LEVELS } },
    { planned: { from: at(6), events: [noteOn(7, 3)] } },
    { cut: at(4) },
  );

  expect(timeline).toEqual({
    end: at(4),
    events: [noteOn(1, 1)],
    changes: [change(2, { echo: 5 })],
    pressed: [{ time: at(2), what: { scene: 'Still' } }],
    levels: [],
    planned: [],
  });
});

test('a whole timeline replaces everything', () => {
  const timeline = after(
    { event: noteOn(1, 1) },
    { planned: { from: at(1), events: [noteOn(2, 2)] } },
    { timeline: { end: at(9), events: [noteOn(8, 7)], changes: [], levels: [], scenes: [] } },
  );

  expect(timeline).toEqual({ ...NOTHING_YET, end: at(9), events: [noteOn(8, 7)] });
});

test('a gliding tempo leaves no trace, because nothing shows it', () => {
  const tempo = { time: at(1), event: { tempo: 61_000 } };
  const whole = { end: at(2), events: [tempo], changes: [], levels: [], scenes: [] };

  expect(after({ event: tempo }, { planned: { from: 0, events: [tempo] } })).toEqual(NOTHING_YET);
  expect(after({ timeline: whole }).events).toEqual([]);
});

test('the past beyond reach is forgotten, but not what still sounds from then', () => {
  const instrument = (seconds: number, name: 'bronze' | 'smallGlass') => ({
    time: at(seconds),
    event: { instrument: { element: 'bells' as const, instrument: name, gradual: false } },
  });
  const timeline = after(
    { event: instrument(0, 'smallGlass') },
    { event: harmony(0) },
    { event: noteOn(1, 1) },
    { event: noteOn(2, 2) },
    { event: noteOff(3, 1) },
    { event: instrument(4, 'bronze') },
    { event: harmony(5, { key: 7 }) },
    { change: logged(5, { echo: 5 }) },
    { sceneMark: { time: at(6), name: 'Still' } },
    { levels: { time: at(6), levels: LEVELS } },
    { event: noteOn(12, 3) },
    { change: logged(12, { echo: 6 }) },
    { reach: { earliest: at(10), saved: true } },
  );

  expect(timeline.events).toEqual([
    noteOn(2, 2),
    instrument(4, 'bronze'),
    harmony(5, { key: 7 }),
    noteOn(12, 3),
  ]);
  expect(timeline.changes).toEqual([change(12, { echo: 6 })]);
  expect(timeline.pressed).toEqual([]);
  expect(timeline.levels).toEqual([]);
});

test('a control that glides has its new value from the start of the glide', () => {
  const glide = { time: at(2), change: { glide: { echo: 5 } } };

  expect(after({ change: glide }).changes).toEqual([change(2, { echo: 5 })]);
});

test('buttons are among what was pressed, whether they are told one by one or together', () => {
  const chord = { root: 2, tones: [2, 5, 9, 0] };
  const moment = { time: 0, key: 2, mode: 'dorian' as const, chord, instruments: [] };
  const courses = [{ stay: moment }, 'free' as const, { moveOn: moment }];
  const changes = courses.map((course, index) => ({ time: at(index), change: { course } }));
  const scenes = [
    // The scene that the timeline started with was not pressed.
    { time: 0, name: 'Everyday' },
    { time: at(3), name: 'Everyday' },
    { time: at(4), name: null },
  ];
  const pressed = [
    { time: at(0), what: 'stay' },
    { time: at(2), what: 'moveOn' },
    { time: at(3), what: { scene: 'Everyday' } },
  ];

  const each = after(
    ...changes.map((change) => ({ change })),
    ...scenes.map((sceneMark) => ({ sceneMark })),
  );
  expect(each).toEqual({ ...NOTHING_YET, end: at(4), pressed });
  const whole = after({ timeline: { end: at(4), events: [], changes, levels: [], scenes } });
  expect(whole).toEqual(each);
});
