import type { Palette } from './palette';
import type { Shape } from './shapes';

/** Distance between the lines that stand for noise, and their thickness. */
const HATCHING = {
  finelyHatched: { distance: 4, thickness: 1.1 },
  hatched: { distance: 5, thickness: 2 },
};

/** Fills shapes in their colours, or all in one. */
export function fillShapes(
  context: CanvasRenderingContext2D,
  shapes: Shape[],
  size: { width: number; height: number },
  palette: Palette,
  single?: string,
): void {
  for (const { path, fill, style } of shapes) {
    const colour = single ?? fill;
    if (style === 'hatched' || style === 'finelyHatched') {
      hatch(context, path, colour, size, HATCHING[style]);
      continue;
    }
    if (style === 'layered' && single === undefined) {
      context.globalAlpha = 0.78;
      context.globalCompositeOperation = palette.isNight ? 'screen' : 'multiply';
    }
    context.fillStyle = colour;
    context.fill(path);
    context.globalAlpha = 1;
    context.globalCompositeOperation = 'source-over';
  }
}

function hatch(
  context: CanvasRenderingContext2D,
  path: Path2D,
  colour: Shape['fill'],
  { width, height }: { width: number; height: number },
  { distance, thickness }: { distance: number; thickness: number },
): void {
  context.save();
  context.clip(path);
  context.strokeStyle = colour;
  context.lineWidth = thickness;
  context.beginPath();
  for (let x = -height; x < width + height; x += distance) {
    context.moveTo(x, 0);
    context.lineTo(x + height * 0.5, height);
  }
  context.stroke();
  context.restore();
}
