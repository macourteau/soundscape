import { expect, test } from 'vitest';
import { downloadName } from './downloads';

test('a download is named after the time, and keeps its kind and number', () => {
  const now = new Date(2026, 0, 5, 9, 7);
  expect(downloadName('notes.mid', now)).toBe('soundscape-2026-01-05-0907.mid');
  expect(downloadName('recording-2.wav', now)).toBe('soundscape-2026-01-05-0907-2.wav');
});
