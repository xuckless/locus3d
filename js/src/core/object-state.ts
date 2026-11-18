// Internal per-object state behind Object3D's accessors (one non-enumerable `_n` property, so own keys match three).
import type { Matrix3 } from '../math/Matrix3.ts';
import type { Matrix4 } from '../math/Matrix4.ts';
import type { Vector3 } from '../math/Vector3.ts';
import type { DirtySet } from '../runtime/dirty.ts';
import type { RecordStore } from '../runtime/records.ts';
import type { Object_Kind } from '../abi/abi.ts';
import type { Layers } from './Layers.ts';
import type { Object3D } from './Object3D.ts';
import type { ObjectMatrix4 } from './ObjectMatrix4.ts';
import type { TransformOwner } from './transform-storage.ts';
import { accessMatrices } from './world-matrix.ts';

/** An object's link to its engine slot; null while detached. Bound for life (released when collected). */
export interface ObjectBinding {
  readonly store: RecordStore;
  /** Global slot in the object pool. */
  readonly slot: number;
  readonly generation: number;
  /** Dirty cells of the slot's chunk (dirty.ts) and the slot's index inside the chunk. */
  readonly dirty: Uint8Array;
  readonly cell: number;
  /** Dirty set of the object's root (a rendered root's set, or the store's orphan set): home of its transforms. */
  set: DirtySet;
  /** In set.exposed: matrices may have changed since `copies` (what the engine holds) were taken. */
  exposed: boolean;
  /** matrix (0..15) and matrixWorld (16..31) as the engine holds them; allocated on first exposure. */
  copies: Float64Array | null;
  /** Send the local matrix with the next commit regardless of the copy (Local_From_Main was just switched on). */
  forceLocal: boolean;
}

/** Per-object state; also the owner object-owned math facades report writes and accesses to. */
export class NodeState implements TransformOwner {
  matrix: Matrix4 | null = null;
  matrixWorld: Matrix4 | null = null;
  modelViewMatrix: Matrix4 | null = null;
  normalMatrix: Matrix3 | null = null;
  matrixWorldNeedsUpdate = false;
  visible = true;
  pivot: Vector3 | null = null;
  /** Newest deferred-update epoch this object's matrices reflect (world-matrix.ts). */
  resolved = 0;
  /** As a root: epoch of its newest deferred update (0 = never). */
  deferred = 0;
  /** As a rendered root: its dirty set in the store that renders it. */
  rootSet: DirtySet | null = null;
  /** Cached root and "forced" (matrixAutoUpdate somewhere from the root down to here), valid while stamp = clock. */
  root: Object3D | null = null;
  forced = false;
  stamp = -1;
  /** Children with matrixAutoUpdate false (the only ones a deferred update visits eagerly), or null if none. */
  manual: Set<Object3D> | null = null;
  binding: ObjectBinding | null = null;
  /** Engine object kind and the subclass's extra node-record fields (Mesh: geometry, material); one shared function per class. */
  kind: ObjectKindName = 'Object';
  writeKindFields: ((o: Object3D, store: RecordStore, nodeAddress: number) => void) | null = null;
  /** Values behind the tracked render-field accessors (core/render-tracking.ts); unused by classes that do not track. */
  geometry: unknown = undefined;
  material: unknown = undefined;
  renderOrder = 0;
  frustumCulled = true;
  layers: Layers | null = null;

  constructor(readonly self: Object3D, public matrixAutoUpdate: boolean, public matrixWorldAutoUpdate: boolean) {}

  _accessMatrices(): void {
    accessMatrices(this.self);
  }
}

export const createNodeState = (self: Object3D, matrixAutoUpdate: boolean, matrixWorldAutoUpdate: boolean): NodeState =>
  new NodeState(self, matrixAutoUpdate, matrixWorldAutoUpdate);

/** The internal state of an object. */
export const node = (o: Object3D): NodeState => (o as unknown as { _n: NodeState })._n;

/** Engine object kinds a facade can be (schema enum Object_Kind without the free-slot value). */
export type ObjectKindName = Exclude<keyof typeof Object_Kind, 'None'>;

/** The elements array of an object matrix without the access hook. */
export const rawElements = (m: Matrix4): number[] => ((m as ObjectMatrix4)._e ?? m.elements) as number[];
