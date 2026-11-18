// An object's quaternion: a Quaternion (same prototype, constructor and own keys) whose _x, _y, _z, _w (the fields every
// Quaternion method reads and writes) are own accessors over transform storage (transform-storage.ts).
import { Quaternion } from '../math/Quaternion.ts';
import type { RealArray } from '../runtime/real.ts';
import { COMPONENT_ACCESSORS, createTransformFacade, type TransformStorage } from './transform-storage.ts';

export type ObjectQuaternion = Quaternion & TransformStorage;

const LEADING: PropertyDescriptorMap = { isQuaternion: { value: true, writable: true, enumerable: true, configurable: true } };
const ACCESSORS: PropertyDescriptorMap = {
  _x: COMPONENT_ACCESSORS[0]!, _y: COMPONENT_ACCESSORS[1]!, _z: COMPONENT_ACCESSORS[2]!, _w: COMPONENT_ACCESSORS[3]!,
};

/** A facade over `storage[index..index + 3]` (the object's detached storage until it is bound). */
export const createObjectQuaternion = (storage: RealArray, index: number): ObjectQuaternion =>
  createTransformFacade(Quaternion.prototype, LEADING, ACCESSORS, storage, index);
