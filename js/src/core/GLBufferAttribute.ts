// An attribute backed by an existing WebGL buffer instead of a typed array; behaviour-identical to three.js
// GLBufferAttribute. Translated from three.js r187 src/core/GLBufferAttribute.js
// The locus3d engine has no WebGL buffers: a geometry whose position is a GLBufferAttribute is not drawn (COMPAT.md).

export class GLBufferAttribute {

  declare readonly isGLBufferAttribute: true;
  declare name: string;
  declare buffer: WebGLBuffer;
  declare type: GLenum;
  declare itemSize: number;
  declare elementSize: 1 | 2 | 4;
  declare count: number;
  declare normalized: boolean;
  declare version: number;

  constructor( buffer: WebGLBuffer, type: GLenum, itemSize: number, elementSize: 1 | 2 | 4, count: number, normalized = false ) {

    ( this as { isGLBufferAttribute: boolean } ).isGLBufferAttribute = true;

    this.name = '';

    this.buffer = buffer;

    this.type = type;

    this.itemSize = itemSize;

    this.elementSize = elementSize;

    this.count = count;

    this.normalized = normalized;

    this.version = 0;

  }

  set needsUpdate( value: boolean ) {

    if ( value === true ) this.version ++;

  }

  setBuffer( buffer: WebGLBuffer ): this {

    this.buffer = buffer;

    return this;

  }

  setType( type: GLenum, elementSize: 1 | 2 | 4 ): this {

    this.type = type;
    this.elementSize = elementSize;

    return this;

  }

  setItemSize( itemSize: number ): this {

    this.itemSize = itemSize;

    return this;

  }

  setCount( count: number ): this {

    this.count = count;

    return this;

  }

}
