// Type-level test (checked by `pnpm typecheck`): Object3D, Group and Scene and @types/three's declarations are
// assignable in both directions where TypeScript allows it.
//
// three -> locus3d cannot hold: js/src/math/Euler.ts declares `_x, _y, _z, _order` (three's runtime fields) as class
// fields, which @types/three's Euler lacks, so `rotation` (and, through event `target`, every Object3D subclass)
// differs. That is a math-port typing choice, not an Object3D one.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { Group } from '../objects/Group.ts';
import { Scene } from '../scenes/Scene.ts';
import { Object3D } from './Object3D.ts';

it('Object3D <-> THREE.Object3D', () => {
  const a: THREE.Object3D = new Object3D();
  // @ts-expect-error three's Euler lacks the _x/_y/_z/_order fields our Euler declares (see header)
  const b: Object3D = new THREE.Object3D();
  const c: THREE.Object3D = new Object3D().add(new Object3D(), new Object3D());
  expect([a, b, c]).toHaveLength(3);
});

it('Group <-> THREE.Group', () => {
  const a: THREE.Group = new Group();
  // @ts-expect-error three's Euler lacks the _x/_y/_z/_order fields our Euler declares (see header)
  const b: Group = new THREE.Group();
  expect([a, b]).toHaveLength(2);
});

it('Scene <-> THREE.Scene', () => {
  const a: THREE.Scene = new Scene();
  // @ts-expect-error three's Euler lacks the _x/_y/_z/_order fields our Euler declares (see header)
  const b: Scene = new THREE.Scene();
  expect([a, b]).toHaveLength(2);
});
