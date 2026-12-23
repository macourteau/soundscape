import { expect, test } from 'vitest';
import { ChunkQueue } from './chunk-queue';

/** A chunk of four frames that count up from `first`. The right channel is negative. */
function chunk(first: number): Float32Array<ArrayBuffer> {
  const left = [first, first + 1, first + 2, first + 3];
  return Float32Array.from([...left, ...left.map((sample) => -sample)]);
}

function read(queue: ChunkQueue, frames: number) {
  const left = new Float32Array(frames).fill(NaN);
  const right = new Float32Array(frames).fill(NaN);
  const gapBegins = queue.read(left, right);
  return { left: [...left], right: [...right], gapBegins };
}

test('plays chunks in order, across their edges, and hands them back', () => {
  const recycled: Float32Array[] = [];
  const queue = new ChunkQueue((used) => recycled.push(used));
  const [first, second] = [chunk(1), chunk(5)];
  queue.push(first);
  queue.push(second);

  expect(read(queue, 3)).toEqual({ left: [1, 2, 3], right: [-1, -2, -3], gapBegins: false });
  expect(recycled).toEqual([]);
  expect(read(queue, 3)).toEqual({ left: [4, 5, 6], right: [-4, -5, -6], gapBegins: false });
  expect(recycled).toEqual([first]);
  expect(read(queue, 2).left).toEqual([7, 8]);
  expect(recycled).toEqual([first, second]);
  expect(queue.report()).toMatchObject({ playedFrames: 8, gaps: 0, reserveFrames: 0 });
});

test('fills a gap with silence and counts it once', () => {
  const queue = new ChunkQueue(() => undefined);
  queue.push(chunk(1));
  expect(read(queue, 6)).toEqual({
    left: [1, 2, 3, 4, 0, 0],
    right: [-1, -2, -3, -4, 0, 0],
    gapBegins: true,
  });
  expect(read(queue, 6).gapBegins).toBe(false);
  expect(queue.report()).toMatchObject({ playedFrames: 4, gaps: 1, missingFrames: 8 });

  queue.push(chunk(5));
  expect(read(queue, 4).left).toEqual([5, 6, 7, 8]);
  expect(read(queue, 1).gapBegins).toBe(true);
  expect(queue.report().gaps).toBe(2);
});

test('silence before the first chunk is not a gap', () => {
  const queue = new ChunkQueue(() => undefined);
  expect(read(queue, 2)).toEqual({ left: [0, 0], right: [0, 0], gapBegins: false });
  expect(queue.started).toBe(false);
  expect(queue.report()).toMatchObject({ gaps: 0, missingFrames: 0 });
});

test('reports the lowest reserve since the last report', () => {
  const queue = new ChunkQueue(() => undefined);
  queue.push(chunk(1));
  read(queue, 3);
  queue.push(chunk(5));
  expect(queue.report()).toMatchObject({ reserveFrames: 5, lowestReserveFrames: 1 });
  expect(queue.report().lowestReserveFrames).toBe(5);
});

test('a replacement drops what was not played yet, and counts it as passed', () => {
  const recycled: Float32Array[] = [];
  const queue = new ChunkQueue((used) => recycled.push(used));
  queue.push(chunk(1));
  queue.push(chunk(5));
  read(queue, 3);
  queue.replace([chunk(20), chunk(24)]);
  expect(queue.report()).toMatchObject({ playedFrames: 8, reserveFrames: 8, gaps: 0 });
  expect(read(queue, 5).left).toEqual([20, 21, 22, 23, 24]);
  expect(recycled).toHaveLength(1);
});
