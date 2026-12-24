import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { ContextKeeper } from './context-keeper';

/** An audio context whose state only changes when a test says so. */
class FakeContext extends EventTarget {
  state: AudioContextState = 'suspended';
  readonly resume = vi.fn(() => Promise.resolve());

  become(state: AudioContextState): void {
    this.state = state;
    this.dispatchEvent(new Event('statechange'));
  }
}

let context: FakeContext;
let keeper: ContextKeeper;
const onStopped = vi.fn();

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(console, 'debug').mockImplementation(() => undefined);
  vi.spyOn(console, 'warn').mockImplementation(() => undefined);
  context = new FakeContext();
  keeper = new ContextKeeper(context, onStopped);
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  onStopped.mockReset();
});

/** Starts as a press of play does. Forgets that the context was asked for that. */
async function start(): Promise<void> {
  const started = keeper.start();
  context.become('running');
  await started;
  context.resume.mockClear();
}

test('a short stop passes, and the context is asked once to run again', async () => {
  await start();
  // The browser refuses, and ends the interruption itself.
  context.resume.mockRejectedValue(new Error('interrupted'));
  context.become('interrupted');
  await vi.advanceTimersByTimeAsync(500);
  context.become('running');
  await vi.advanceTimersByTimeAsync(5000);

  expect(context.resume).toHaveBeenCalledOnce();
  expect(onStopped).not.toHaveBeenCalled();
  expect(keeper.isWanted).toBe(true);
});

test('a stop that lasts is told once, however often the context comes and goes', async () => {
  await start();
  context.become('suspended');
  context.become('running');
  context.become('suspended');
  await vi.advanceTimersByTimeAsync(5000);

  expect(context.resume).toHaveBeenCalledOnce();
  expect(onStopped).toHaveBeenCalledOnce();
  expect(keeper.isWanted).toBe(false);
});

test('nothing happens while no sound is wanted', async () => {
  context.become('running');
  context.become('suspended');
  await start();
  // Paused by the listener, just after the browser stopped the context.
  context.become('suspended');
  keeper.end();
  context.resume.mockClear();
  context.become('running');
  context.become('suspended');
  await vi.advanceTimersByTimeAsync(5000);

  expect(context.resume).not.toHaveBeenCalled();
  expect(onStopped).not.toHaveBeenCalled();
});

test('the end of the last pause does not count as a stop', async () => {
  context.resume.mockReturnValue(new Promise(() => undefined));
  void keeper.start();
  context.become('suspended');
  await vi.advanceTimersByTimeAsync(0);

  expect(context.resume).toHaveBeenCalledOnce();
});

test('a start that the browser refuses or that the device fails is told', async () => {
  context.resume.mockRejectedValue(new Error('no'));
  await keeper.start();
  await vi.advanceTimersByTimeAsync(1000);
  expect(onStopped).toHaveBeenCalledTimes(1);

  context.resume.mockReturnValue(new Promise(() => undefined));
  void keeper.start();
  await vi.advanceTimersByTimeAsync(5000);
  // It may take its time, until there is an error.
  expect(onStopped).toHaveBeenCalledTimes(1);
  context.dispatchEvent(new Event('error'));
  await vi.advanceTimersByTimeAsync(1000);
  expect(onStopped).toHaveBeenCalledTimes(2);

  context.state = 'interrupted';
  void keeper.start();
  await vi.advanceTimersByTimeAsync(1000);
  expect(onStopped).toHaveBeenCalledTimes(3);
});
