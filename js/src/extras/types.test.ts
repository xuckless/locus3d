// Type-level test (checked by `pnpm typecheck`): the extras classes and @types/three's declarations are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { Controls } from './Controls.ts';
import { DataUtils } from './DataUtils.ts';
import { ShapeUtils } from './ShapeUtils.ts';
import { TextureUtils } from './TextureUtils.ts';
import { ImageUtils } from './ImageUtils.ts';
import { Earcut } from './Earcut.ts';
import { Vector2 } from '../math/Vector2.ts';

class MyControls extends Controls<{}, THREE.Object3D> {}
class TheirControls extends THREE.Controls<{}, THREE.Object3D> {}

it('Controls <-> THREE.Controls', () => {
  const a: THREE.Controls<{}, THREE.Object3D> = new MyControls(new THREE.Object3D());
  // @types/three declares only object, domElement and enabled; three's Controls also has state, keys, mouseButtons and touches.
  // @ts-expect-error the reverse direction cannot hold for those members
  const b: Controls<{}, THREE.Object3D> = new TheirControls(new THREE.Object3D());
  expect([a, b]).toHaveLength(2);
});

it('DataUtils <-> THREE.DataUtils', () => {
  const a: typeof THREE.DataUtils = DataUtils;
  const b: typeof DataUtils = THREE.DataUtils;
  expect([a, b]).toHaveLength(2);
});

it('ShapeUtils <-> THREE.ShapeUtils', () => {
  const a: typeof THREE.ShapeUtils = ShapeUtils;
  const b: typeof ShapeUtils = THREE.ShapeUtils;
  // three's Vector2 satisfies the structural contour point; so does ours
  ShapeUtils.area([new THREE.Vector2(), new Vector2()]);
  expect([a, b]).toHaveLength(2);
});

it('TextureUtils <-> THREE.TextureUtils', () => {
  const a: typeof THREE.TextureUtils = TextureUtils;
  // @types/three declares TextureUtils as a plain object, while three's source is a class with static members, so `prototype` is missing.
  // @ts-expect-error the reverse direction cannot hold for that member
  const b: typeof TextureUtils = THREE.TextureUtils;
  TextureUtils.fill(new THREE.Texture()); // a real Texture satisfies TextureLike
  expect([a, b]).toHaveLength(2);
});

it('Earcut <-> THREE earcut', () => {
  expect(Earcut.triangulate([0, 0, 1, 0, 0, 1])).toEqual([1, 2, 0]);
});

it('ImageUtils <-> THREE.ImageUtils', () => {
  const a: typeof THREE.ImageUtils = ImageUtils;
  const b: typeof ImageUtils = THREE.ImageUtils;
  // type-only checks of the overloads (never called: there is no DOM in node)
  const overloads = (image: HTMLImageElement, data: ImageData) => {
    const url: string = ImageUtils.getDataURL(data);
    const canvas: HTMLCanvasElement = ImageUtils.sRGBToLinear(image);
    const raw: { data: ImageData['data']; width: number; height: number } = ImageUtils.sRGBToLinear(data);
    const theirs: { data: ImageData['data']; width: number; height: number } = THREE.ImageUtils.sRGBToLinear(data);
    return [url, canvas, raw, theirs];
  };
  expect([a, b, overloads]).toHaveLength(3);
});
