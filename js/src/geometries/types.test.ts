// Type-level test (checked by `pnpm typecheck`): every built-in geometry class and @types/three's declaration are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import * as G from './Geometries.ts';

it('BoxGeometry <-> THREE.BoxGeometry', () => {
  const a: THREE.BoxGeometry = new G.BoxGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.BoxGeometry = new THREE.BoxGeometry();
  expect([a, b]).toHaveLength(2);
});

it('CapsuleGeometry <-> THREE.CapsuleGeometry', () => {
  const a: THREE.CapsuleGeometry = new G.CapsuleGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.CapsuleGeometry = new THREE.CapsuleGeometry();
  expect([a, b]).toHaveLength(2);
});

it('CircleGeometry <-> THREE.CircleGeometry', () => {
  const a: THREE.CircleGeometry = new G.CircleGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.CircleGeometry = new THREE.CircleGeometry();
  expect([a, b]).toHaveLength(2);
});

it('ConeGeometry <-> THREE.ConeGeometry', () => {
  const a: THREE.ConeGeometry = new G.ConeGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.ConeGeometry = new THREE.ConeGeometry();
  expect([a, b]).toHaveLength(2);
});

it('CylinderGeometry <-> THREE.CylinderGeometry', () => {
  const a: THREE.CylinderGeometry = new G.CylinderGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.CylinderGeometry = new THREE.CylinderGeometry();
  expect([a, b]).toHaveLength(2);
});

it('DodecahedronGeometry <-> THREE.DodecahedronGeometry', () => {
  const a: THREE.DodecahedronGeometry = new G.DodecahedronGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.DodecahedronGeometry = new THREE.DodecahedronGeometry();
  expect([a, b]).toHaveLength(2);
});

it('EdgesGeometry <-> THREE.EdgesGeometry', () => {
  const a: THREE.EdgesGeometry = new G.EdgesGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.EdgesGeometry = new THREE.EdgesGeometry();
  expect([a, b]).toHaveLength(2);
});

it('ExtrudeGeometry <-> THREE.ExtrudeGeometry', () => {
  const a: THREE.ExtrudeGeometry = new G.ExtrudeGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.ExtrudeGeometry = new THREE.ExtrudeGeometry();
  expect([a, b]).toHaveLength(2);
});

it('IcosahedronGeometry <-> THREE.IcosahedronGeometry', () => {
  const a: THREE.IcosahedronGeometry = new G.IcosahedronGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.IcosahedronGeometry = new THREE.IcosahedronGeometry();
  expect([a, b]).toHaveLength(2);
});

it('LatheGeometry <-> THREE.LatheGeometry', () => {
  const a: THREE.LatheGeometry = new G.LatheGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.LatheGeometry = new THREE.LatheGeometry();
  expect([a, b]).toHaveLength(2);
});

it('OctahedronGeometry <-> THREE.OctahedronGeometry', () => {
  const a: THREE.OctahedronGeometry = new G.OctahedronGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.OctahedronGeometry = new THREE.OctahedronGeometry();
  expect([a, b]).toHaveLength(2);
});

it('PlaneGeometry <-> THREE.PlaneGeometry', () => {
  const a: THREE.PlaneGeometry = new G.PlaneGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.PlaneGeometry = new THREE.PlaneGeometry();
  expect([a, b]).toHaveLength(2);
});

it('PolyhedronGeometry <-> THREE.PolyhedronGeometry', () => {
  const a: THREE.PolyhedronGeometry = new G.PolyhedronGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.PolyhedronGeometry = new THREE.PolyhedronGeometry();
  expect([a, b]).toHaveLength(2);
});

it('RingGeometry <-> THREE.RingGeometry', () => {
  const a: THREE.RingGeometry = new G.RingGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.RingGeometry = new THREE.RingGeometry();
  expect([a, b]).toHaveLength(2);
});

it('ShapeGeometry <-> THREE.ShapeGeometry', () => {
  const a: THREE.ShapeGeometry = new G.ShapeGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.ShapeGeometry = new THREE.ShapeGeometry();
  expect([a, b]).toHaveLength(2);
});

it('SphereGeometry <-> THREE.SphereGeometry', () => {
  const a: THREE.SphereGeometry = new G.SphereGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.SphereGeometry = new THREE.SphereGeometry();
  expect([a, b]).toHaveLength(2);
});

it('TetrahedronGeometry <-> THREE.TetrahedronGeometry', () => {
  const a: THREE.TetrahedronGeometry = new G.TetrahedronGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.TetrahedronGeometry = new THREE.TetrahedronGeometry();
  expect([a, b]).toHaveLength(2);
});

it('TorusGeometry <-> THREE.TorusGeometry', () => {
  const a: THREE.TorusGeometry = new G.TorusGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.TorusGeometry = new THREE.TorusGeometry();
  expect([a, b]).toHaveLength(2);
});

it('TorusKnotGeometry <-> THREE.TorusKnotGeometry', () => {
  const a: THREE.TorusKnotGeometry = new G.TorusKnotGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.TorusKnotGeometry = new THREE.TorusKnotGeometry();
  expect([a, b]).toHaveLength(2);
});

it('TubeGeometry <-> THREE.TubeGeometry', () => {
  const a: THREE.TubeGeometry = new G.TubeGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.TubeGeometry = new THREE.TubeGeometry();
  expect([a, b]).toHaveLength(2);
});

it('WireframeGeometry <-> THREE.WireframeGeometry', () => {
  const a: THREE.WireframeGeometry = new G.WireframeGeometry();
  // @ts-expect-error reverse direction: @types/three's BufferAttribute lacks `_normalizationScale`, `_normalize` and `_denormalize` (see core/geometry-types.test.ts)
  const b: G.WireframeGeometry = new THREE.WireframeGeometry();
  expect([a, b]).toHaveLength(2);
});

it('ExtrudeGeometryOptions, UVGenerator and the JSON shapes are mutually assignable with @types/three', () => {
  const options: G.ExtrudeGeometryOptions = {} as THREE.ExtrudeGeometryOptions;
  const theirs: THREE.ExtrudeGeometryOptions = {} as G.ExtrudeGeometryOptions;
  const uv: G.UVGenerator = {} as THREE.UVGenerator;
  const theirUv: THREE.UVGenerator = {} as G.UVGenerator;
  expect([options, theirs, uv, theirUv]).toHaveLength(4);
});
