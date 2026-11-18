// An InterleavedBuffer whose attributes advance per instance; behaviour-identical to three.js InstancedInterleavedBuffer.
// Translated from three.js r187 src/core/InstancedInterleavedBuffer.js

import type { TypedArray } from '../math/MathInterfaces.ts';
import { InterleavedBuffer } from './InterleavedBuffer.ts';
import type { InterleavedBufferJSON, InterleavedData } from './InterleavedBuffer.ts';

export class InstancedInterleavedBuffer extends InterleavedBuffer {

  declare readonly isInstancedInterleavedBuffer: true;
  declare meshPerAttribute: number;

  constructor( array: TypedArray, stride: number, meshPerAttribute = 1 ) {

    super( array, stride );

    ( this as { isInstancedInterleavedBuffer: boolean } ).isInstancedInterleavedBuffer = true;

    this.meshPerAttribute = meshPerAttribute;

  }

  // `source` typed as @types/three does; three copies `meshPerAttribute` from an InstancedInterleavedBuffer.
  override copy( source: InterleavedBuffer ): this {

    super.copy( source );

    this.meshPerAttribute = ( source as InstancedInterleavedBuffer ).meshPerAttribute;

    return this;

  }

  override clone( data: InterleavedData ): InstancedInterleavedBuffer {

    const ib = super.clone( data ) as InstancedInterleavedBuffer;

    ib.meshPerAttribute = this.meshPerAttribute;

    return ib;

  }

  override toJSON( data: InterleavedData ): InterleavedBufferJSON & { isInstancedInterleavedBuffer: true; meshPerAttribute: number } {

    const json = super.toJSON( data ) as InterleavedBufferJSON & { isInstancedInterleavedBuffer: true; meshPerAttribute: number };

    json.isInstancedInterleavedBuffer = true;
    json.meshPerAttribute = this.meshPerAttribute;

    return json;

  }

}
