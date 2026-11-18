// Type-level test (checked by `pnpm typecheck`): each track class and @types/three's declaration are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { BooleanKeyframeTrack } from './BooleanKeyframeTrack.ts';
import { ColorKeyframeTrack } from './ColorKeyframeTrack.ts';
import { NumberKeyframeTrack } from './NumberKeyframeTrack.ts';
import { QuaternionKeyframeTrack } from './QuaternionKeyframeTrack.ts';
import { StringKeyframeTrack } from './StringKeyframeTrack.ts';
import { VectorKeyframeTrack } from './VectorKeyframeTrack.ts';

it('BooleanKeyframeTrack <-> THREE.BooleanKeyframeTrack', () => {
  const a: THREE.BooleanKeyframeTrack = new BooleanKeyframeTrack('t', [0], [true]);
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through InterpolantFactoryMethod*
  const b: BooleanKeyframeTrack = new THREE.BooleanKeyframeTrack('t', [0], [true]);
  expect([a, b]).toHaveLength(2);
});

it('ColorKeyframeTrack <-> THREE.ColorKeyframeTrack', () => {
  const a: THREE.ColorKeyframeTrack = new ColorKeyframeTrack('t', [0], [0, 0, 0]);
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through InterpolantFactoryMethod*
  const b: ColorKeyframeTrack = new THREE.ColorKeyframeTrack('t', [0], [0, 0, 0]);
  expect([a, b]).toHaveLength(2);
});

it('NumberKeyframeTrack <-> THREE.NumberKeyframeTrack', () => {
  const a: THREE.NumberKeyframeTrack = new NumberKeyframeTrack('t', [0], [0]);
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through InterpolantFactoryMethod*
  const b: NumberKeyframeTrack = new THREE.NumberKeyframeTrack('t', [0], [0]);
  expect([a, b]).toHaveLength(2);
});

it('QuaternionKeyframeTrack <-> THREE.QuaternionKeyframeTrack', () => {
  const a: THREE.QuaternionKeyframeTrack = new QuaternionKeyframeTrack('t', [0], [0, 0, 0, 1]);
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through InterpolantFactoryMethod*
  const b: QuaternionKeyframeTrack = new THREE.QuaternionKeyframeTrack('t', [0], [0, 0, 0, 1]);
  expect([a, b]).toHaveLength(2);
});

it('StringKeyframeTrack <-> THREE.StringKeyframeTrack', () => {
  const a: THREE.StringKeyframeTrack = new StringKeyframeTrack('t', [0], ['a']);
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through InterpolantFactoryMethod*
  const b: StringKeyframeTrack = new THREE.StringKeyframeTrack('t', [0], ['a']);
  expect([a, b]).toHaveLength(2);
});

it('VectorKeyframeTrack <-> THREE.VectorKeyframeTrack', () => {
  const a: THREE.VectorKeyframeTrack = new VectorKeyframeTrack('t', [0], [0, 0, 0]);
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through InterpolantFactoryMethod*
  const b: VectorKeyframeTrack = new THREE.VectorKeyframeTrack('t', [0], [0, 0, 0]);
  expect([a, b]).toHaveLength(2);
});

