// Pixel comparison of two PNG buffers with pixelmatch; returns counts and an optional diff image.
import pixelmatch from 'pixelmatch';
import { PNG } from 'pngjs';

export interface DiffResult {
  width: number;
  height: number;
  diffPixels: number;
  diffRatio: number;
  diffPng: Buffer;
}

export class SizeMismatchError extends Error {}

export const diffPngs = (a: Buffer, b: Buffer, pixelThreshold: number): DiffResult => {
  const imgA = PNG.sync.read(a);
  const imgB = PNG.sync.read(b);
  if (imgA.width !== imgB.width || imgA.height !== imgB.height) {
    throw new SizeMismatchError(`image sizes differ: ${imgA.width}x${imgA.height} vs ${imgB.width}x${imgB.height}`);
  }
  const { width, height } = imgA;
  const out = new PNG({ width, height });
  const diffPixels = pixelmatch(imgA.data, imgB.data, out.data, width, height, { threshold: pixelThreshold });
  return { width, height, diffPixels, diffRatio: diffPixels / (width * height), diffPng: PNG.sync.write(out) };
};
