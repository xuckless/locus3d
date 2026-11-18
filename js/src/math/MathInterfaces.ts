// Minimal structural shapes of out-of-scope Three classes that math methods accept (no runtime imports, no cycles).

import type { CoordinateSystem } from '../constants.ts';
import type { Box3 } from './Box3.ts';
import type { Matrix4 } from './Matrix4.ts';
import type { Sphere } from './Sphere.ts';
import type { Vector2 } from './Vector2.ts';
import type { Vector3 } from './Vector3.ts';

/** What `Vector*.fromBufferAttribute` and friends read from a BufferAttribute / InterleavedBufferAttribute. */
export interface BufferAttributeLike {
  getX(index: number): number;
  getY(index: number): number;
  getZ(index: number): number;
  getW(index: number): number;
}

/** What `Vector3.project` / `unproject` read from a Camera. */
export interface CameraLike {
  matrixWorld: Matrix4;
  matrixWorldInverse: Matrix4;
  projectionMatrix: Matrix4;
  projectionMatrixInverse: Matrix4;
}

/** What `Vector3.setFromSpherical` reads from a Spherical. */
export interface SphericalLike {
  radius: number;
  phi: number;
  theta: number;
}

/** What `Vector3.setFromCylindrical` reads from a Cylindrical. */
export interface CylindricalLike {
  radius: number;
  theta: number;
  y: number;
}

/** The typed-array union three's Interpolant works on (same members as three's `TypedArray`). */
export type TypedArray =
  | Int8Array
  | Uint8Array
  | Uint8ClampedArray
  | Int16Array
  | Uint16Array
  | Int32Array
  | Uint32Array
  | Float32Array
  | Float64Array;

/** What `Box3.setFromBufferAttribute` reads from a BufferAttribute / InterleavedBufferAttribute. */
export interface CountedBufferAttributeLike extends BufferAttributeLike {
  count: number;
}

/** What `Box3.expandByObject` reads from `object.geometry` (a BufferGeometry). */
export interface BoundingBoxGeometryLike {
  boundingBox: Box3 | null;
  getAttribute( name: string ): CountedBufferAttributeLike | undefined;
  computeBoundingBox(): void;
}

/** What `Box3.setFromObject` / `expandByObject` read from an Object3D (Mesh, InstancedMesh, BatchedMesh, ...). */
export interface BoundingBoxObjectLike {
  matrixWorld: Matrix4;
  children: BoundingBoxObjectLike[];
  geometry?: BoundingBoxGeometryLike | undefined;
  boundingBox?: Box3 | null | undefined;
  isMesh?: boolean | undefined;
  isInstancedMesh?: boolean | undefined;
  isBatchedMesh?: boolean | undefined;
  updateWorldMatrix( updateParents: boolean, updateChildren: boolean ): void;
  getVertexPosition?( index: number, target: Vector3 ): Vector3;
  computeBoundingBox?(): void;
}

/** What `Frustum.intersectsObject` reads from an Object3D: its own or its geometry's bounding sphere. */
export interface BoundingSphereObjectLike {
  matrixWorld: Matrix4;
  geometry?: { boundingSphere: Sphere | null; computeBoundingSphere(): void } | undefined;
  boundingSphere?: Sphere | null | undefined;
  computeBoundingSphere?(): void;
}

/** What `Frustum.intersectsSprite` reads from a Sprite. */
export interface SpriteLike {
  center: Vector2;
  matrixWorld: Matrix4;
}

/** What `FrustumArray.setFromArrayCamera` reads from each camera of an ArrayCamera. */
export interface FrustumCameraLike {
  projectionMatrix: Matrix4;
  matrixWorldInverse: Matrix4;
  coordinateSystem: CoordinateSystem;
  reversedDepth: boolean;
}

/** What `FrustumArray.setFromArrayCamera` reads from an ArrayCamera. */
export interface ArrayCameraLike {
  cameras: FrustumCameraLike[];
}
