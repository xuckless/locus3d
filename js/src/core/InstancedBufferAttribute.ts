// A BufferAttribute that advances per instance (every `meshPerAttribute` instances) instead of per vertex;
// behaviour-identical to three.js InstancedBufferAttribute. Translated from three.js r187 src/core/InstancedBufferAttribute.js

import type { TypedArray } from '../math/MathInterfaces.ts';
import { BufferAttribute } from './BufferAttribute.ts';
import type { BufferAttributeJSON } from './BufferAttribute.ts';

export class InstancedBufferAttribute extends BufferAttribute {

  declare readonly isInstancedBufferAttribute: true;
  declare meshPerAttribute: number;

  constructor( array: TypedArray, itemSize: number, normalized?: boolean, meshPerAttribute = 1 ) {

    super( array, itemSize, normalized );

    ( this as { isInstancedBufferAttribute: boolean } ).isInstancedBufferAttribute = true;

    this.meshPerAttribute = meshPerAttribute;

  }

  override copy( source: InstancedBufferAttribute ): this {

    super.copy( source );

    this.meshPerAttribute = source.meshPerAttribute;

    return this;

  }

  override toJSON(): BufferAttributeJSON & { meshPerAttribute: number; isInstancedBufferAttribute: true } {

    const data = super.toJSON() as BufferAttributeJSON & { meshPerAttribute: number; isInstancedBufferAttribute: true };

    data.meshPerAttribute = this.meshPerAttribute;

    data.isInstancedBufferAttribute = true;

    return data;

  }

}
