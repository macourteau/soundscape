import { HUES } from '../music';

/** The colours of the page, as the style sheet defines them. */
export interface Palette {
  ground: string;
  heard: string;
  pale: string;
  ink: string;
  soft: string;
  recorded: string;
  hues: string[];
  isNight: boolean;
}

export function readPalette(): Palette {
  const style = getComputedStyle(document.documentElement);
  const colour = (name: string) => style.getPropertyValue(`--${name}`).trim();
  return {
    ground: colour('ground'),
    heard: colour('heard'),
    pale: colour('pale'),
    ink: colour('ink'),
    soft: colour('soft'),
    recorded: colour('hue-2'),
    hues: Array.from({ length: HUES }, (_, index) => colour(`hue-${index}`)),
    isNight: document.documentElement.dataset.page === 'night',
  };
}
