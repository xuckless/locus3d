// An object's position or scale: a Vector3 (same prototype, constructor and own keys) whose x, y, z are own accessors
// over transform storage (transform-storage.ts). A write is one store plus two dirty-byte stores (dirty.ts).
import { Vector3 } from '../math/Vector3.ts';
import type { RealArray } from '../runtime/real.ts';
import { COMPONENT_ACCESSORS, createTransformFacade, type TransformStorage } from './transform-storage.ts';

export type ObjectVector3 = Vector3 & TransformStorage;

const ACCESSORS: PropertyDescriptorMap = { x: COMPONENT_ACCESSORS[0]!, y: COMPONENT_ACCESSORS[1]!, z: COMPONENT_ACCESSORS[2]! };

/** A facade over `storage[index..index + 2]` (the object's detached storage until it is bound). */
export const createObjectVector3 = (storage: RealArray, index: number): ObjectVector3 =>
  createTransformFacade(Vector3.prototype, {}, ACCESSORS, storage, index);
