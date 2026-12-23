import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import type { ControlChange } from '../../audio/messages';
import { ControlSender } from './command-sender';

const sent: [number, ControlChange][] = [];
let sender: ControlSender;

beforeEach(() => {
  vi.useFakeTimers();
  sent.length = 0;
  sender = new ControlSender((...call) => sent.push(call));
});

afterEach(() => {
  vi.useRealTimers();
});

test('a dragged slider sends its first value, then the latest one at intervals', () => {
  for (let step = 1; step <= 30; step++) {
    sender.change(step, { reverb: step });
    vi.advanceTimersByTime(10);
  }
  vi.advanceTimersByTime(1000);

  expect(sent.map(([number]) => number)).toEqual([1, 10, 20, 30]);
});

test('controls do not hold each other up', () => {
  sender.change(1, { reverb: 1 });
  sender.change(2, { echo: 1 });

  expect(sent).toHaveLength(2);
});

test('what is waiting goes out before the next command, and only once', () => {
  sender.change(1, { reverb: 1 });
  sender.change(2, { reverb: 2 });
  sender.flush();
  expect(sent.map(([number]) => number)).toEqual([1, 2]);

  vi.advanceTimersByTime(1000);
  expect(sent).toHaveLength(2);
});
