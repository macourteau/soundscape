import { describe, expect, test } from 'vitest';
import { FOOT, layOut, type Room, ROWS, TOP } from './layout';

const PAGES: [Room, number, number][] = [
  ['narrow', 320, 568],
  ['narrow', 390, 844],
  ['middle', 720, 800],
  ['middle', 1119, 700],
  ['wide', 1120, 700],
  ['wide', 1280, 800],
  ['wide', 2560, 1440],
];

describe.each(PAGES)('a %s page of %d by %d', (room, width, height) => {
  const layout = layOut(room, width, height);

  test('has rows that fill the height without a gap', () => {
    let top = TOP;
    for (const { element } of ROWS) {
      const row = layout.rows[element];
      expect(row.top).toBeCloseTo(top);
      expect(row.height).toBeGreaterThanOrEqual(40);
      top += row.height;
    }
    expect(top + FOOT).toBeCloseTo(layout.height);
  });

  test('keeps the controls inside the page and beside each other', () => {
    const { open, sliders, instruments, wanders } = layout;
    const name = open.names;
    expect(open.present).toBeGreaterThan(-60);
    expect(name).toBeGreaterThan(open.present);
    expect(sliders.width).toBeGreaterThanOrEqual(120);
    expect(sliders.left + sliders.width).toBeLessThanOrEqual(wanders);
    if (room !== 'narrow') expect(sliders.left + sliders.width).toBeLessThan(instruments);
    expect(wanders + 44).toBeLessThanOrEqual(width);
  });
});
