// Unit test: diffPngs counts differing pixels and rejects size mismatches.
import { PNG } from 'pngjs';
import { describe, expect, it } from 'vitest';
import { diffPngs, SizeMismatchError } from './diff.ts';

const solid = (w: number, h: number, rgb: [number, number, number], dot?: [number, number, number]) => {
  const png = new PNG({ width: w, height: h });
  for (let i = 0; i < w * h; i++) png.data.set([...(i === 0 && dot ? dot : rgb), 255], i * 4);
  return PNG.sync.write(png);
};

describe('diffPngs', () => {
  it('reports zero for identical images', () => {
    expect(diffPngs(solid(4, 4, [10, 20, 30]), solid(4, 4, [10, 20, 30]), 0.1).diffPixels).toBe(0);
  });
  it('counts a changed pixel', () => {
    const r = diffPngs(solid(4, 4, [10, 20, 30]), solid(4, 4, [10, 20, 30], [255, 0, 0]), 0.1);
    expect(r.diffPixels).toBe(1);
    expect(r.diffRatio).toBeCloseTo(1 / 16);
  });
  it('throws on size mismatch', () => {
    expect(() => diffPngs(solid(4, 4, [0, 0, 0]), solid(5, 4, [0, 0, 0]), 0.1)).toThrow(SizeMismatchError);
  });
});
