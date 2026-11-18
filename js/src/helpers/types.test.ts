// Type-level test (checked by `pnpm typecheck`): the helper classes and @types/three's declarations are mutually assignable where TypeScript
// allows it. Every helper extends Object3D, so every pinned gap has the cause documented in objects/types.test.ts: @types/three's Euler lacks the
// `_x/_y/_z/_order` fields ours declares, which TypeScript reaches through the event `target` of addEventListener (forward direction) and through
// the inherited members (reverse direction: Object3D, Line and Mesh members that mention it). The helpers' own members (constructor parameters,
// `light`, `camera`, `box`, `plane`, `bones`, `update`, `setColors`, ...) match @types/three's.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { PerspectiveCamera } from '../cameras/PerspectiveCamera.ts';
import { DirectionalLight } from '../lights/DirectionalLight.ts';
import { HemisphereLight } from '../lights/HemisphereLight.ts';
import { PointLight } from '../lights/PointLight.ts';
import { SpotLight } from '../lights/SpotLight.ts';
import { Box3 } from '../math/Box3.ts';
import { Plane } from '../math/Plane.ts';
import { Bone } from '../objects/Bone.ts';
import { Mesh } from '../objects/Mesh.ts';
import { ArrowHelper } from './ArrowHelper.ts';
import { AxesHelper } from './AxesHelper.ts';
import { Box3Helper } from './Box3Helper.ts';
import { BoxHelper } from './BoxHelper.ts';
import { CameraHelper } from './CameraHelper.ts';
import { DirectionalLightHelper } from './DirectionalLightHelper.ts';
import { GridHelper } from './GridHelper.ts';
import { HemisphereLightHelper } from './HemisphereLightHelper.ts';
import { PlaneHelper } from './PlaneHelper.ts';
import { PointLightHelper } from './PointLightHelper.ts';
import { PolarGridHelper } from './PolarGridHelper.ts';
import { SkeletonHelper } from './SkeletonHelper.ts';
import { SpotLightHelper } from './SpotLightHelper.ts';

it('ArrowHelper <-> THREE.ArrowHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.ArrowHelper = new ArrowHelper();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: ArrowHelper = new THREE.ArrowHelper();
  expect([a, b]).toHaveLength(2);
});

it('AxesHelper <-> THREE.AxesHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.AxesHelper = new AxesHelper();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: AxesHelper = new THREE.AxesHelper();
  expect([a, b]).toHaveLength(2);
});

it('GridHelper <-> THREE.GridHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.GridHelper = new GridHelper();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: GridHelper = new THREE.GridHelper();
  expect([a, b]).toHaveLength(2);
});

it('PolarGridHelper <-> THREE.PolarGridHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.PolarGridHelper = new PolarGridHelper();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: PolarGridHelper = new THREE.PolarGridHelper();
  expect([a, b]).toHaveLength(2);
});

it('Box3Helper <-> THREE.Box3Helper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.Box3Helper = new Box3Helper(new Box3());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: Box3Helper = new THREE.Box3Helper(new THREE.Box3());
  expect([a, b]).toHaveLength(2);
});

it('BoxHelper <-> THREE.BoxHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.BoxHelper = new BoxHelper(new Mesh());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: BoxHelper = new THREE.BoxHelper(new THREE.Mesh());
  expect([a, b]).toHaveLength(2);
});

it('CameraHelper <-> THREE.CameraHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.CameraHelper = new CameraHelper(new PerspectiveCamera());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: CameraHelper = new THREE.CameraHelper(new THREE.PerspectiveCamera());
  expect([a, b]).toHaveLength(2);
});

it('DirectionalLightHelper <-> THREE.DirectionalLightHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.DirectionalLightHelper = new DirectionalLightHelper(new DirectionalLight());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: DirectionalLightHelper = new THREE.DirectionalLightHelper(new THREE.DirectionalLight());
  expect([a, b]).toHaveLength(2);
});

it('HemisphereLightHelper <-> THREE.HemisphereLightHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.HemisphereLightHelper = new HemisphereLightHelper(new HemisphereLight());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: HemisphereLightHelper = new THREE.HemisphereLightHelper(new THREE.HemisphereLight());
  expect([a, b]).toHaveLength(2);
});

it('PlaneHelper <-> THREE.PlaneHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.PlaneHelper = new PlaneHelper(new Plane());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: PlaneHelper = new THREE.PlaneHelper(new THREE.Plane());
  expect([a, b]).toHaveLength(2);
});

it('PointLightHelper <-> THREE.PointLightHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.PointLightHelper = new PointLightHelper(new PointLight());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: PointLightHelper = new THREE.PointLightHelper(new THREE.PointLight());
  expect([a, b]).toHaveLength(2);
});

it('SkeletonHelper <-> THREE.SkeletonHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.SkeletonHelper = new SkeletonHelper(new Bone());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: SkeletonHelper = new THREE.SkeletonHelper(new THREE.Bone());
  expect([a, b]).toHaveLength(2);
});

it('SpotLightHelper <-> THREE.SpotLightHelper', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.SpotLightHelper = new SpotLightHelper(new SpotLight());
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: SpotLightHelper = new THREE.SpotLightHelper(new THREE.SpotLight());
  expect([a, b]).toHaveLength(2);
});

