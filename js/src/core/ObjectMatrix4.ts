// An object's matrix or matrixWorld: a plain Matrix4 whose `elements` is an own accessor that first settles a pending
// deferred world-matrix update and records that main may change it (js/src/core/world-matrix.ts). Matrix4 methods read
// `this.elements`, so in-place math goes through the same hook. The array itself is a plain Array, as in three.
import { Matrix4, type Matrix4Tuple } from '../math/Matrix4.ts';
import type { TransformOwner } from './transform-storage.ts';

export type ObjectMatrix4 = Matrix4 & { _e: Matrix4Tuple; _o: TransformOwner };

const ELEMENTS: PropertyDescriptor & ThisType<ObjectMatrix4> = {
  enumerable: true,
  configurable: true,
  get() { this._o._accessMatrices(); return this._e; },
  set(value: Matrix4Tuple) { this._o._accessMatrices(); this._e = value; },
};

/** Built from Object.create, not by redefining a Matrix4's `elements` (see createTransformFacade). */
export const createObjectMatrix4 = (owner: TransformOwner): ObjectMatrix4 => {
  const m = Object.create(Matrix4.prototype) as ObjectMatrix4;
  Object.defineProperty(m, 'elements', ELEMENTS);
  Object.defineProperties(m, { _e: { writable: true, value: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1] }, _o: { value: owner } });
  return m;
};
