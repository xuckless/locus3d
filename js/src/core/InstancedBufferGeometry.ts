// A BufferGeometry drawn `instanceCount` times with per-instance attributes; behaviour-identical to three.js
// InstancedBufferGeometry. Translated from three.js r187 src/core/InstancedBufferGeometry.js
// The engine does not draw instances yet: it is rendered like a plain BufferGeometry (COMPAT.md).

import { BufferGeometry } from './BufferGeometry.ts';
import type { BufferGeometryJSON } from './BufferGeometry.ts';

export class InstancedBufferGeometry extends BufferGeometry {

  declare readonly isInstancedBufferGeometry: true;
  declare instanceCount: number;

  constructor() {

    super();

    ( this as { isInstancedBufferGeometry: boolean } ).isInstancedBufferGeometry = true;

    this.type = 'InstancedBufferGeometry';
    this.instanceCount = Infinity;

  }

  override copy( source: InstancedBufferGeometry ): this {

    super.copy( source );

    this.instanceCount = source.instanceCount;

    return this;

  }

  override toJSON(): BufferGeometryJSON & { instanceCount: number; isInstancedBufferGeometry: true } {

    const data = super.toJSON() as BufferGeometryJSON & { instanceCount: number; isInstancedBufferGeometry: true };

    data.instanceCount = this.instanceCount;

    data.isInstancedBufferGeometry = true;

    return data;

  }

}
