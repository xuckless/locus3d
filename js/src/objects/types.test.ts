// Type-level test (checked by `pnpm typecheck`): the objects and Raycaster are assignable to @types/three's declarations, and the
// reverse where it can hold. The reverse direction of every Object3D subclass is a pinned gap with one cause: @types/three's Euler lacks
// the `_x/_y/_z/_order` fields ours declares (see core/object3d-types.test.ts). Where the forward direction also fails it is the same
// cause, reached through the event `target` of addEventListener (TypeScript only reports it for some of the classes).
import { expect, it } from 'vitest';
import * as THREE from 'three';
import type * as THREE_WEBGPU from 'three/webgpu';
import { Raycaster } from '../core/Raycaster.ts';
import type { Intersection } from '../core/Raycaster.ts';
import { BatchedMesh } from './BatchedMesh.ts';
import { Bone } from './Bone.ts';
import { ClippingGroup } from './ClippingGroup.ts';
import { InstancedMesh } from './InstancedMesh.ts';
import type { InstancedMeshJSON } from './InstancedMesh.ts';
import { Line } from './Line.ts';
import { LineLoop } from './LineLoop.ts';
import { LineSegments } from './LineSegments.ts';
import { LOD } from './LOD.ts';
import type { LODJSON } from './LOD.ts';
import { Points } from './Points.ts';
import { Skeleton } from './Skeleton.ts';
import type { SkeletonJSON } from './Skeleton.ts';
import { SkinnedMesh } from './SkinnedMesh.ts';
import { Sprite } from './Sprite.ts';
import type { SpriteJSON } from './Sprite.ts';

it('Raycaster <-> THREE.Raycaster', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.Raycaster = new Raycaster();
  // @ts-expect-error @types/three's Camera lacks the `_reversedDepth` field ours declares
  const b: Raycaster = new THREE.Raycaster();
  const hits: Intersection[] = a.intersectObject(new THREE.Object3D());
  // @ts-expect-error the Euler difference: our Object3D is not assignable from three's
  const theirs: THREE.Intersection[] = new Raycaster().intersectObjects([new THREE.Object3D()]);
  expect([a, b, hits, theirs]).toHaveLength(4);
});

it('Line, LineSegments, LineLoop <-> THREE', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.Line = new Line();
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const b: THREE.LineSegments = new LineSegments();
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const c: THREE.LineLoop = new LineLoop();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const d: Line = new THREE.Line();
  expect([a, b, c, d]).toHaveLength(4);
});

it('Points <-> THREE.Points', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.Points = new Points();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: Points = new THREE.Points();
  expect([a, b]).toHaveLength(2);
});

it('Sprite <-> THREE.Sprite', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.Sprite = new Sprite();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: Sprite = new THREE.Sprite();
  const json: SpriteJSON = a.toJSON();
  const theirs: THREE.SpriteJSON = new Sprite().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('Bone, ClippingGroup, LOD <-> THREE', () => {
  const a: THREE.Bone = new Bone();
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const b: THREE.LOD = new LOD();
  const c: THREE_WEBGPU.ClippingGroup = new ClippingGroup();
  const json: LODJSON = b.toJSON();
  const theirs: THREE.LODJSON = new LOD().toJSON();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const d: LOD = new THREE.LOD();
  expect([a, b, c, d, json, theirs]).toHaveLength(6);
});

it('Skeleton <-> THREE.Skeleton', () => {
  const a: THREE.Skeleton = new Skeleton();
  // @ts-expect-error its `bones` are three's Bones: the Euler difference, through the event target
  const b: Skeleton = new THREE.Skeleton();
  const json: SkeletonJSON = a.toJSON();
  const theirs: THREE.SkeletonJSON = new Skeleton().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('InstancedMesh, SkinnedMesh, BatchedMesh <-> THREE', () => {
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const a: THREE.InstancedMesh = new InstancedMesh(undefined, undefined, 1);
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const b: THREE.SkinnedMesh = new SkinnedMesh();
  // @ts-expect-error the Euler difference, through the event target (see the note at the top of the file)
  const c: THREE.BatchedMesh = new BatchedMesh(1, 1);
  const json: InstancedMeshJSON = a.toJSON();
  expect([a, b, c, json]).toHaveLength(4);
});
