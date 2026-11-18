// One typed array holding several interleaved vertex attributes (position, normal, ... per vertex); behaviour-identical
// to three.js InterleavedBuffer. Translated from three.js r187 src/core/InterleavedBuffer.js
// Locus-only: `count` and `version` are own accessors so that a change reaches the engine binding of the buffer
// (core/geometry-binding.ts); their values, enumerability and key order are three's.

import { generateUUID } from '../math/MathUtils.ts';
import { StaticDrawUsage } from '../constants.ts';
import type { Usage } from '../constants.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import type { UpdateRange } from './BufferAttribute.ts';
import { defineTracked } from './geometry-binding.ts';


/** What `toJSON` returns. */
export interface InterleavedBufferJSON {
  uuid: string;
  buffer: string;
  type: string;
  stride: number;
  usage?: Usage;
}

/** The shared-data table `clone(data)` and `toJSON(data)` fill (three's `data` argument). */
export interface InterleavedData {
  arrayBuffers?: Record<string, ArrayBufferLike | number[]>;
  interleavedBuffers?: Record<string, unknown>;
}

export class InterleavedBuffer {

  declare readonly isInterleavedBuffer: true;
  declare array: TypedArray;
  declare stride: number;
  declare count: number;
  declare usage: Usage;
  declare updateRanges: UpdateRange[];
  declare version: number;
  declare uuid: string;
  constructor( array: TypedArray, stride: number ) {

    ( this as { isInterleavedBuffer: boolean } ).isInterleavedBuffer = true;

    this.array = array;

    this.stride = stride;

    defineTracked( this, 'count', array !== undefined ? array.length / stride : 0 );

    this.usage = StaticDrawUsage;

    this.updateRanges = [];

    defineTracked( this, 'version', 0 );

    this.uuid = generateUUID();

  }

  /** Called after the renderer copied `array` for upload (three: after the GPU transfer). */
  onUploadCallback(): void {}

  set needsUpdate( value: boolean ) {

    if ( value === true ) this.version ++;

  }

  setUsage( value: Usage ): this {

    this.usage = value;

    return this;

  }

  addUpdateRange( start: number, count: number ): void {

    this.updateRanges.push( { start, count } );

  }

  clearUpdateRanges(): void {

    this.updateRanges.length = 0;

  }

  copy( source: InterleavedBuffer ): this {

    this.array = new ( source.array.constructor as new ( array: ArrayLike<number> ) => TypedArray )( source.array );
    this.count = source.count;
    this.stride = source.stride;
    this.usage = source.usage;

    return this;

  }

  // @types/three declares the argument as an InterleavedBufferAttribute; three reads `stride` and `array`, i.e. an InterleavedBuffer.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  copyAt( index1: number, interleavedBuffer: any, index2: number ): this {

    index1 *= this.stride;
    index2 *= interleavedBuffer.stride;

    for ( let i = 0, l = this.stride; i < l; i ++ ) {

      this.array[ index1 + i ] = interleavedBuffer.array[ index2 + i ]!;

    }

    return this;

  }

  set( value: ArrayLike<number>, offset = 0 ): this {

    this.array.set( value, offset );

    return this;

  }

  clone( data: InterleavedData ): InterleavedBuffer {

    if ( data.arrayBuffers === undefined ) {

      data.arrayBuffers = {};

    }

    const key = getArrayKey( this.array );

    if ( data.arrayBuffers[ key ] === undefined ) {

      data.arrayBuffers[ key ] = this.array.slice( 0 ).buffer;

    }

    const array = new ( this.array.constructor as new ( buffer: ArrayBufferLike ) => TypedArray )( data.arrayBuffers[ key ] as ArrayBufferLike );

    const ib = new ( this.constructor as new ( array: TypedArray, stride: number ) => InterleavedBuffer )( array, this.stride );
    ib.setUsage( this.usage );

    return ib;

  }

  onUpload( callback: () => void ): this {

    this.onUploadCallback = callback;

    return this;

  }

  toJSON( data: InterleavedData ): InterleavedBufferJSON {

    if ( data.arrayBuffers === undefined ) {

      data.arrayBuffers = {};

    }

    const key = getArrayKey( this.array );

    if ( data.arrayBuffers[ key ] === undefined ) {

      data.arrayBuffers[ key ] = Array.from( new Uint32Array( this.array.slice( 0 ).buffer ) );

    }

    //

    const json: InterleavedBufferJSON = {
      uuid: this.uuid,
      buffer: key,
      type: this.array.constructor.name,
      stride: this.stride
    };

    json.usage = this.usage;

    return json;

  }

}

// Returns the key under which the data of the given typed array is shared when cloning or serializing.
// Interleaved buffers can be views at different offsets into the same array buffer (e.g. the interleaved
// accessors of a glTF buffer view), so only views over the same range share their data.
function getArrayKey( array: TypedArray ): string {

  const buffer = array.buffer as ArrayBufferLike & { _uuid?: string };

  // generate UUID for array buffer if necessary

  if ( buffer._uuid === undefined ) {

    buffer._uuid = generateUUID();

  }

  if ( array.byteOffset === 0 && array.byteLength === buffer.byteLength ) return buffer._uuid;

  return buffer._uuid + ':' + array.byteOffset + ':' + array.byteLength;

}
