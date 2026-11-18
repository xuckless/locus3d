// Type-level test (checked by `pnpm typecheck`): the camera classes are assignable to @types/three's declarations, and the reverse
// where it can hold. The reverse direction is a pinned gap with one cause: every Object3D subclass carries `rotation`, and
// @types/three's Euler lacks the `_x/_y/_z/_order` fields ours declares (see core/object3d-types.test.ts).
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { ArrayCamera } from './ArrayCamera.ts';
import { Camera } from './Camera.ts';
import { OrthographicCamera } from './OrthographicCamera.ts';
import type { OrthographicCameraJSON } from './OrthographicCamera.ts';
import { PerspectiveCamera } from './PerspectiveCamera.ts';
import type { PerspectiveCameraJSON } from './PerspectiveCamera.ts';
import { StereoCamera } from './StereoCamera.ts';

it('Camera <-> THREE.Camera', () => {
  const a: THREE.Camera = new Camera();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: Camera = new THREE.Camera();
  expect([a, b]).toHaveLength(2);
});

it('PerspectiveCamera <-> THREE.PerspectiveCamera', () => {
  const a: THREE.PerspectiveCamera = new PerspectiveCamera();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: PerspectiveCamera = new THREE.PerspectiveCamera();
  const json: PerspectiveCameraJSON = a.toJSON();
  const theirs: THREE.PerspectiveCameraJSON = new PerspectiveCamera().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('OrthographicCamera <-> THREE.OrthographicCamera', () => {
  const a: THREE.OrthographicCamera = new OrthographicCamera();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: OrthographicCamera = new THREE.OrthographicCamera();
  const json: OrthographicCameraJSON = a.toJSON();
  const theirs: THREE.OrthographicCameraJSON = new OrthographicCamera().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('ArrayCamera <-> THREE.ArrayCamera', () => {
  const a: THREE.ArrayCamera = new ArrayCamera([new PerspectiveCamera()]);
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: ArrayCamera = new THREE.ArrayCamera();
  expect([a, b]).toHaveLength(2);
});

it('StereoCamera <-> THREE.StereoCamera', () => {
  const a: THREE.StereoCamera = new StereoCamera();
  // @ts-expect-error reverse direction: StereoCamera.cameraL/cameraR are PerspectiveCameras, see the note at the top of the file
  const b: StereoCamera = new THREE.StereoCamera();
  expect([a, b]).toHaveLength(2);
});
