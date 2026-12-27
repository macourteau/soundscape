import { expect, test } from 'vitest';
import { Playhead } from './playhead';

const move = (frame: number, time: number, dropped = false) => ({
  moved: { frame, time, dropped },
});

test('a move counts from the frame at which it is heard', () => {
  const head = new Playhead();
  head.follow(move(0, 1000));
  head.advanceTo(500);
  head.follow(move(700, 90));

  expect(head.position).toBe(1500);
  head.advanceTo(699);
  expect(head.position).toBe(1699);
  head.advanceTo(700);
  expect(head.position).toBe(90);
  head.advanceTo(750);
  expect(head.position).toBe(140);
});

test('several moves can be on their way', () => {
  const head = new Playhead();
  head.follow(move(0, 0));
  head.follow(move(100, 5000));
  head.follow(move(200, 9000));

  head.advanceTo(150);
  expect(head.position).toBe(5050);
  head.advanceTo(200);
  expect(head.position).toBe(9000);
});

test('a move during a pause counts at once, and a late report does not take it back', () => {
  const head = new Playhead();
  head.follow(move(0, 0));
  head.advanceTo(100);
  head.follow(move(400, 9000, true));
  head.advanceTo(120);

  expect([head.playedFrames, head.position]).toEqual([400, 9000]);
});

test('playback goes to the target of a seek, then to the move that is not heard yet', () => {
  const head = new Playhead();
  head.follow(move(0, 9000));
  head.advanceTo(100);
  expect(head.destination).toBe(9100);

  head.follow({ seek: { target: 5000, asking: false, percent: 0 } });
  expect(head.destination).toBe(5000);
  head.follow(move(300, 5000));
  head.follow({ seek: null });
  expect(head.position).toBe(9100);
  expect(head.destination).toBe(5000);

  head.advanceTo(350);
  expect(head.destination).toBe(5050);
});

test('a seek that is given up leads nowhere', () => {
  const head = new Playhead();
  head.follow(move(0, 9000));
  head.follow({ seek: { target: 5000, asking: true, percent: 0 } });
  head.follow({ seek: null });

  expect(head.destination).toBe(9000);
});
