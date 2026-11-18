// A view of one attribute (itemSize components at `offset`) inside an InterleavedBuffer; behaviour-identical to three.js
// InterleavedBufferAttribute. Translated from three.js r187 src/core/InterleavedBufferAttribute.js

import { Vector3 } from '../math/Vector3.ts';
import { denormalize, normalize, getNormalizationScale } from '../math/MathUtils.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import type { Matrix3 } from '../math/Matrix3.ts';
import type { Matrix4 } from '../math/Matrix4.ts';
import { log } from '../utils.ts';
import { BufferAttribute } from './BufferAttribute.ts';
import type { InterleavedBuffer, InterleavedData } from './InterleavedBuffer.ts';

/** What `toJSON(data)` returns; without `data` it returns a de-interleaved BufferAttribute JSON. */
export interface InterleavedBufferAttributeJSON {
  isInterleavedBufferAttribute: true;
  itemSize: number;
  data: string;
  offset: number;
  normalized: boolean;
}

type NormalizableArray = Parameters<typeof normalize>[1];

const _vector = /*@__PURE__*/ new Vector3();

export class InterleavedBufferAttribute {

  declare readonly isInterleavedBufferAttribute: true;
  declare name: string;
  declare data: InterleavedBuffer;
  declare itemSize: number;
  declare offset: number;
  declare normalized: boolean;
  /** @internal Cached normalization factor (three's private field). */
  declare _normalizationScale: number | undefined;

  constructor( interleavedBuffer: InterleavedBuffer, itemSize: number, offset: number, normalized = false ) {

    ( this as { isInterleavedBufferAttribute: boolean } ).isInterleavedBufferAttribute = true;

    this.name = '';

    this.data = interleavedBuffer;

    this.itemSize = itemSize;

    this.offset = offset;

    this.normalized = normalized;

    this._normalizationScale = interleavedBuffer !== undefined ? getNormalizationScale( interleavedBuffer.array ) : undefined;

  }

  get count(): number {

    return this.data.count;

  }

  get array(): TypedArray {

    return this.data.array;

  }

  set needsUpdate( value: boolean ) {

    this.data.needsUpdate = value;

  }

  applyMatrix4( m: Matrix4 ): this {

    for ( let i = 0, l = this.data.count; i < l; i ++ ) {

      _vector.fromBufferAttribute( this, i );

      _vector.applyMatrix4( m );

      this.setXYZ( i, _vector.x, _vector.y, _vector.z );

    }

    return this;

  }

  applyNormalMatrix( m: Matrix3 ): this {

    for ( let i = 0, l = this.count; i < l; i ++ ) {

      _vector.fromBufferAttribute( this, i );

      _vector.applyNormalMatrix( m );

      this.setXYZ( i, _vector.x, _vector.y, _vector.z );

    }

    return this;

  }

  transformDirection( m: Matrix4 ): this {

    for ( let i = 0, l = this.count; i < l; i ++ ) {

      _vector.fromBufferAttribute( this, i );

      _vector.transformDirection( m );

      this.setXYZ( i, _vector.x, _vector.y, _vector.z );

    }

    return this;

  }

  getComponent( index: number, component: number ): number {

    let value = this.array[ index * this.data.stride + this.offset + component ]!;

    if ( this.normalized ) value = this._denormalize( value );

    return value;

  }

  setComponent( index: number, component: number, value: number ): this {

    if ( this.normalized ) value = this._normalize( value );

    this.data.array[ index * this.data.stride + this.offset + component ] = value;

    return this;

  }

  setX( index: number, x: number ): this {

    if ( this.normalized ) x = this._normalize( x );

    this.data.array[ index * this.data.stride + this.offset ] = x;

    return this;

  }

  setY( index: number, y: number ): this {

    if ( this.normalized ) y = this._normalize( y );

    this.data.array[ index * this.data.stride + this.offset + 1 ] = y;

    return this;

  }

  setZ( index: number, z: number ): this {

    if ( this.normalized ) z = this._normalize( z );

    this.data.array[ index * this.data.stride + this.offset + 2 ] = z;

    return this;

  }

  setW( index: number, w: number ): this {

    if ( this.normalized ) w = this._normalize( w );

    this.data.array[ index * this.data.stride + this.offset + 3 ] = w;

    return this;

  }

  getX( index: number ): number {

    let x = this.data.array[ index * this.data.stride + this.offset ]!;

    if ( this.normalized ) x = this._denormalize( x );

    return x;

  }

  getY( index: number ): number {

    let y = this.data.array[ index * this.data.stride + this.offset + 1 ]!;

    if ( this.normalized ) y = this._denormalize( y );

    return y;

  }

  getZ( index: number ): number {

    let z = this.data.array[ index * this.data.stride + this.offset + 2 ]!;

    if ( this.normalized ) z = this._denormalize( z );

    return z;

  }

  getW( index: number ): number {

    let w = this.data.array[ index * this.data.stride + this.offset + 3 ]!;

    if ( this.normalized ) w = this._denormalize( w );

    return w;

  }

  setXY( index: number, x: number, y: number ): this {

    index = index * this.data.stride + this.offset;

    if ( this.normalized ) {

      x = this._normalize( x );
      y = this._normalize( y );

    }

    this.data.array[ index + 0 ] = x;
    this.data.array[ index + 1 ] = y;

    return this;

  }

  setXYZ( index: number, x: number, y: number, z: number ): this {

    index = index * this.data.stride + this.offset;

    if ( this.normalized ) {

      x = this._normalize( x );
      y = this._normalize( y );
      z = this._normalize( z );

    }

    this.data.array[ index + 0 ] = x;
    this.data.array[ index + 1 ] = y;
    this.data.array[ index + 2 ] = z;

    return this;

  }

  setXYZW( index: number, x: number, y: number, z: number, w: number ): this {

    index = index * this.data.stride + this.offset;

    if ( this.normalized ) {

      x = this._normalize( x );
      y = this._normalize( y );
      z = this._normalize( z );
      w = this._normalize( w );

    }

    this.data.array[ index + 0 ] = x;
    this.data.array[ index + 1 ] = y;
    this.data.array[ index + 2 ] = z;
    this.data.array[ index + 3 ] = w;

    return this;

  }

  clone(): BufferAttribute;
  clone( data: InterleavedData ): InterleavedBufferAttribute;
  clone( data?: InterleavedData ): BufferAttribute | InterleavedBufferAttribute {

    if ( data === undefined ) {

      log( 'InterleavedBufferAttribute.clone(): Cloning an interleaved buffer attribute will de-interleave buffer data.' );

      const array: number[] = [];

      for ( let i = 0; i < this.count; i ++ ) {

        const index = i * this.data.stride + this.offset;

        for ( let j = 0; j < this.itemSize; j ++ ) {

          array.push( this.data.array[ index + j ]! );

        }

      }

      return new BufferAttribute( new ( this.array.constructor as new ( array: number[] ) => TypedArray )( array ), this.itemSize, this.normalized );

    } else {

      if ( data.interleavedBuffers === undefined ) {

        data.interleavedBuffers = {};

      }

      if ( data.interleavedBuffers[ this.data.uuid ] === undefined ) {

        data.interleavedBuffers[ this.data.uuid ] = this.data.clone( data );

      }

      return new InterleavedBufferAttribute( data.interleavedBuffers[ this.data.uuid ] as InterleavedBuffer, this.itemSize, this.offset, this.normalized );

    }

  }

  toJSON(): { itemSize: number; type: string; array: number[]; normalized: boolean };
  toJSON( data: InterleavedData ): InterleavedBufferAttributeJSON;
  toJSON( data?: InterleavedData ): InterleavedBufferAttributeJSON | { itemSize: number; type: string; array: number[]; normalized: boolean } {

    if ( data === undefined ) {

      log( 'InterleavedBufferAttribute.toJSON(): Serializing an interleaved buffer attribute will de-interleave buffer data.' );

      const array: number[] = [];

      for ( let i = 0; i < this.count; i ++ ) {

        const index = i * this.data.stride + this.offset;

        for ( let j = 0; j < this.itemSize; j ++ ) {

          array.push( this.data.array[ index + j ]! );

        }

      }

      // de-interleave data and save it as an ordinary buffer attribute for now

      return {
        itemSize: this.itemSize,
        type: this.array.constructor.name,
        array: array,
        normalized: this.normalized
      };

    } else {

      // save as true interleaved attribute

      if ( data.interleavedBuffers === undefined ) {

        data.interleavedBuffers = {};

      }

      if ( data.interleavedBuffers[ this.data.uuid ] === undefined ) {

        data.interleavedBuffers[ this.data.uuid ] = this.data.toJSON( data );

      }

      return {
        isInterleavedBufferAttribute: true,
        itemSize: this.itemSize,
        data: this.data.uuid,
        offset: this.offset,
        normalized: this.normalized
      };

    }

  }

  /** @internal */
  _denormalize( value: number ): number {

    const scale = this._normalizationScale;

    return scale !== undefined ? Math.max( value / scale, - 1.0 ) : denormalize( value, this.data.array as NormalizableArray );

  }

  /** @internal */
  _normalize( value: number ): number {

    const scale = this._normalizationScale;

    return scale !== undefined ? Math.round( value * scale ) : normalize( value, this.data.array as NormalizableArray );

  }

}
