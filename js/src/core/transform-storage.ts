// Object-owned math objects (position, quaternion, scale): plain three math instances whose value properties are own
// accessors over a Real array (own while detached, engine memory once bound). Prototype, constructor, own enumerable
// keys and JSON match three; the four storage fields are non-enumerable.
import { DIRTY_BYTES, touch } from '../runtime/dirty.ts';
import { RealArray } from '../runtime/real.ts';

/** Dirty cells of every detached facade: writes touch it harmlessly (nothing commits a detached object). */
const DETACHED_DIRTY = new Uint8Array(DIRTY_BYTES);

/** What an object-owned matrix reports accesses to (the object's NodeState). */
export interface TransformOwner {
  /** Brings a pending deferred world-matrix update up to date and records that main may change the matrices. */
  _accessMatrices(): void;
}

/** Detached storage of one object's transforms: position at 0, quaternion at 3, scale at 7 (one array per object). */
export const DETACHED_LAYOUT = { position: 0, quaternion: 3, scale: 7, length: 10 } as const;

/** A new object's detached transform storage holding three's defaults (identity quaternion, unit scale). */
export const createDetachedStorage = (): RealArray => {
  const a = new RealArray(DETACHED_LAYOUT.length);
  a[DETACHED_LAYOUT.quaternion + 3] = 1;
  a[DETACHED_LAYOUT.scale] = a[DETACHED_LAYOUT.scale + 1] = a[DETACHED_LAYOUT.scale + 2] = 1;
  return a;
};

/** Storage fields of a transform facade (ObjectVector3, ObjectQuaternion); four, so V8 keeps them all in-object. */
export interface TransformStorage {
  /** Storage and element index of the first component. */
  _a: RealArray;
  _i: number;
  /** Dirty cells of the bound record's chunk and the record's cell (dirty.ts). */
  _t: Uint8Array;
  _k: number;
}

/**
 * Accessors for components 0..3 of a transform facade. Written out per component (no shared closure over the index):
 * V8 inlines each as a constant accessor of the facades' one map. A write is one store plus two dirty-byte stores.
 */
type Storage = TransformStorage;
export const COMPONENT_ACCESSORS: readonly (PropertyDescriptor & ThisType<Storage>)[] = [
  { enumerable: true, configurable: true, get() { return this._a[this._i]; }, set(v: number) { this._a[this._i] = v; touch(this._t, this._k); } },
  { enumerable: true, configurable: true, get() { return this._a[this._i + 1]; }, set(v: number) { this._a[this._i + 1] = v; touch(this._t, this._k); } },
  { enumerable: true, configurable: true, get() { return this._a[this._i + 2]; }, set(v: number) { this._a[this._i + 2] = v; touch(this._t, this._k); } },
  { enumerable: true, configurable: true, get() { return this._a[this._i + 3]; }, set(v: number) { this._a[this._i + 3] = v; touch(this._t, this._k); } },
];

/**
 * A new transform facade with prototype `proto`: `leading` data properties (as the class constructor would assign
 * them), then the component accessors, then the non-enumerable storage fields. Built from Object.create rather than by
 * redefining a constructed instance's data properties: reconfiguring existing properties drops V8 objects into
 * dictionary mode, while adding properties in a fixed order keeps one shared fast map for every facade.
 */
export const createTransformFacade = <T>(proto: object, leading: PropertyDescriptorMap, accessors: PropertyDescriptorMap, storage: RealArray, index: number): T => {
  const f = Object.create(proto) as object;
  Object.defineProperties(f, leading);
  Object.defineProperties(f, accessors);
  Object.defineProperties(f, {
    _a: { writable: true, value: storage },
    _i: { writable: true, value: index },
    _t: { writable: true, value: DETACHED_DIRTY },
    _k: { writable: true, value: 0 },
  });
  return f as T;
};

/** Moves a facade's storage to `array[index..]` (engine memory), keeping its values; writes touch `dirty[cell]`. */
export const rebind = (f: TransformStorage, count: number, array: RealArray, index: number, dirty: Uint8Array, cell: number): void => {
  for (let k = 0; k < count; k++) array[index + k] = f._a[f._i + k]!;
  f._a = array;
  f._i = index;
  f._t = dirty;
  f._k = cell;
};
