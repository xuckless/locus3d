// Typed-array vertex data of a geometry (positions, normals, indices, ...) and its typed variants; behaviour-identical
// to three.js BufferAttribute. Translated from three.js r187 src/core/BufferAttribute.js
// Locus-only: `count` and `version` are own accessors so that a change reaches the engine binding of the attribute
// (core/geometry-binding.ts); their values, enumerability and key order are three's.

import { Vector3 } from '../math/Vector3.ts';
import { Vector2 } from '../math/Vector2.ts';
import { denormalize, normalize, getNormalizationScale } from '../math/MathUtils.ts';
import { StaticDrawUsage, FloatType } from '../constants.ts';
import type { AttributeGPUType, Usage } from '../constants.ts';
import { fromHalfFloat, toHalfFloat } from '../extras/DataUtils.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import type { Matrix3 } from '../math/Matrix3.ts';
import type { Matrix4 } from '../math/Matrix4.ts';
import { EventDispatcher } from './EventDispatcher.ts';
import { defineTracked } from './geometry-binding.ts';

export type { TypedArray };

/** Constructors of the typed arrays a BufferAttribute may hold (three's `TypedArrayConstructor`). */
export type TypedArrayConstructor =
  | Int8ArrayConstructor
  | Uint8ArrayConstructor
  | Uint8ClampedArrayConstructor
  | Int16ArrayConstructor
  | Uint16ArrayConstructor
  | Int32ArrayConstructor
  | Uint32ArrayConstructor
  | Float32ArrayConstructor
  | Float64ArrayConstructor;

/** What `toJSON` returns. */
export interface BufferAttributeJSON {
  itemSize: number;
  type: string;
  array: number[];
  normalized: boolean;
  name?: string;
  usage?: Usage;
  gpuType?: AttributeGPUType;
}

export interface BufferAttributeEventMap {
  dispose: {};
}

/** A range of array elements to upload, see `addUpdateRange`. */
export interface UpdateRange {
  start: number;
  count: number;
}

type NormalizableArray = Parameters<typeof normalize>[1];

const _vector = /*@__PURE__*/ new Vector3();
const _vector2 = /*@__PURE__*/ new Vector2();

let _id = 0;


export class BufferAttribute<TEventMap extends BufferAttributeEventMap = BufferAttributeEventMap> extends EventDispatcher<TEventMap> {

  declare readonly isBufferAttribute: true;
  declare readonly id: number;
  declare name: string;
  declare array: TypedArray;
  declare itemSize: number;
  declare count: number;
  declare normalized: boolean;
  declare usage: Usage;
  declare updateRanges: UpdateRange[];
  declare gpuType: AttributeGPUType;
  declare version: number;
  /** @internal Cached normalization factor (three's private field). */
  declare _normalizationScale: number | undefined;
  constructor( array: TypedArray, itemSize: number, normalized = false ) {

    super();

    if ( Array.isArray( array ) ) {

      throw new TypeError( 'THREE.BufferAttribute: array should be a Typed Array.' );

    }

    ( this as { isBufferAttribute: boolean } ).isBufferAttribute = true;

    Object.defineProperty( this, 'id', { value: _id ++ } );

    this.name = '';

    this.array = array;

    this.itemSize = itemSize;

    defineTracked( this, 'count', array !== undefined ? array.length / itemSize : 0 );

    this.normalized = normalized;

    this.usage = StaticDrawUsage;

    this.updateRanges = [];

    this.gpuType = FloatType;

    defineTracked( this, 'version', 0 );

    this._normalizationScale = array !== undefined ? getNormalizationScale( array ) : undefined;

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

  copy( source: BufferAttribute ): this {

    this.name = source.name;
    this.array = new ( source.array.constructor as new ( array: ArrayLike<number> ) => TypedArray )( source.array );
    this.itemSize = source.itemSize;
    this.count = source.count;
    this.normalized = source.normalized;

    this.usage = source.usage;
    this.gpuType = source.gpuType;

    this._normalizationScale = source._normalizationScale;

    return this;

  }

  copyAt( index1: number, attribute: BufferAttribute, index2: number ): this {

    index1 *= this.itemSize;
    index2 *= attribute.itemSize;

    for ( let i = 0, l = this.itemSize; i < l; i ++ ) {

      this.array[ index1 + i ] = attribute.array[ index2 + i ]!;

    }

    return this;

  }

  copyArray( array: ArrayLike<number> ): this {

    this.array.set( array );

    return this;

  }

  applyMatrix3( m: Matrix3 ): this {

    if ( this.itemSize === 2 ) {

      for ( let i = 0, l = this.count; i < l; i ++ ) {

        _vector2.fromBufferAttribute( this, i );
        _vector2.applyMatrix3( m );

        this.setXY( i, _vector2.x, _vector2.y );

      }

    } else if ( this.itemSize === 3 ) {

      for ( let i = 0, l = this.count; i < l; i ++ ) {

        _vector.fromBufferAttribute( this, i );
        _vector.applyMatrix3( m );

        this.setXYZ( i, _vector.x, _vector.y, _vector.z );

      }

    }

    return this;

  }

  applyMatrix4( m: Matrix4 ): this {

    for ( let i = 0, l = this.count; i < l; i ++ ) {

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

  set( value: ArrayLike<number> | ArrayBufferView, offset = 0 ): this {

    // Matching BufferAttribute constructor, do not normalize the array.
    this.array.set( value as ArrayLike<number>, offset );

    return this;

  }

  getComponent( index: number, component: number ): number {

    let value = this.array[ index * this.itemSize + component ]!;

    if ( this.normalized ) value = this._denormalize( value );

    return value;

  }

  setComponent( index: number, component: number, value: number ): this {

    if ( this.normalized ) value = this._normalize( value );

    this.array[ index * this.itemSize + component ] = value;

    return this;

  }

  getX( index: number ): number {

    let x = this.array[ index * this.itemSize ]!;

    if ( this.normalized ) x = this._denormalize( x );

    return x;

  }

  setX( index: number, x: number ): this {

    if ( this.normalized ) x = this._normalize( x );

    this.array[ index * this.itemSize ] = x;

    return this;

  }

  getY( index: number ): number {

    let y = this.array[ index * this.itemSize + 1 ]!;

    if ( this.normalized ) y = this._denormalize( y );

    return y;

  }

  setY( index: number, y: number ): this {

    if ( this.normalized ) y = this._normalize( y );

    this.array[ index * this.itemSize + 1 ] = y;

    return this;

  }

  getZ( index: number ): number {

    let z = this.array[ index * this.itemSize + 2 ]!;

    if ( this.normalized ) z = this._denormalize( z );

    return z;

  }

  setZ( index: number, z: number ): this {

    if ( this.normalized ) z = this._normalize( z );

    this.array[ index * this.itemSize + 2 ] = z;

    return this;

  }

  getW( index: number ): number {

    let w = this.array[ index * this.itemSize + 3 ]!;

    if ( this.normalized ) w = this._denormalize( w );

    return w;

  }

  setW( index: number, w: number ): this {

    if ( this.normalized ) w = this._normalize( w );

    this.array[ index * this.itemSize + 3 ] = w;

    return this;

  }

  setXY( index: number, x: number, y: number ): this {

    index *= this.itemSize;

    if ( this.normalized ) {

      x = this._normalize( x );
      y = this._normalize( y );

    }

    this.array[ index + 0 ] = x;
    this.array[ index + 1 ] = y;

    return this;

  }

  setXYZ( index: number, x: number, y: number, z: number ): this {

    index *= this.itemSize;

    if ( this.normalized ) {

      x = this._normalize( x );
      y = this._normalize( y );
      z = this._normalize( z );

    }

    this.array[ index + 0 ] = x;
    this.array[ index + 1 ] = y;
    this.array[ index + 2 ] = z;

    return this;

  }

  setXYZW( index: number, x: number, y: number, z: number, w: number ): this {

    index *= this.itemSize;

    if ( this.normalized ) {

      x = this._normalize( x );
      y = this._normalize( y );
      z = this._normalize( z );
      w = this._normalize( w );

    }

    this.array[ index + 0 ] = x;
    this.array[ index + 1 ] = y;
    this.array[ index + 2 ] = z;
    this.array[ index + 3 ] = w;

    return this;

  }

  onUpload( callback: () => void ): this {

    this.onUploadCallback = callback;

    return this;

  }

  clone(): BufferAttribute {

    return new ( this.constructor as new ( array: TypedArray, itemSize: number ) => BufferAttribute )( this.array, this.itemSize ).copy( this );

  }

  toJSON(): BufferAttributeJSON {

    const data: BufferAttributeJSON = {
      itemSize: this.itemSize,
      type: this.array.constructor.name,
      array: Array.from( this.array ),
      normalized: this.normalized
    };

    data.name = this.name;
    data.usage = this.usage;
    data.gpuType = this.gpuType;

    return data;

  }

  dispose(): void {

    this.dispatchEvent( { type: 'dispose' } as never );

  }

  /** @internal */
  _denormalize( value: number ): number {

    const scale = this._normalizationScale;

    return scale !== undefined ? Math.max( value / scale, - 1.0 ) : denormalize( value, this.array as NormalizableArray );

  }

  /** @internal */
  _normalize( value: number ): number {

    const scale = this._normalizationScale;

    return scale !== undefined ? Math.round( value * scale ) : normalize( value, this.array as NormalizableArray );

  }

}

/** Data accepted by the typed-array attribute constructors (anything the typed array constructor accepts). */
type ArraySource = Iterable<number> | ArrayLike<number> | ArrayBuffer | number;

export class Int8BufferAttribute extends BufferAttribute {

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Int8Array( array as ArrayLike<number> ), itemSize, normalized );

  }

}

export class Uint8BufferAttribute extends BufferAttribute {

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Uint8Array( array as ArrayLike<number> ), itemSize, normalized );

  }

}

export class Uint8ClampedBufferAttribute extends BufferAttribute {

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Uint8ClampedArray( array as ArrayLike<number> ), itemSize, normalized );

  }

}

export class Int16BufferAttribute extends BufferAttribute {

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Int16Array( array as ArrayLike<number> ), itemSize, normalized );

  }

}

export class Uint16BufferAttribute extends BufferAttribute {

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Uint16Array( array as ArrayLike<number> ), itemSize, normalized );

  }

}

export class Int32BufferAttribute extends BufferAttribute {

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Int32Array( array as ArrayLike<number> ), itemSize, normalized );

  }

}

export class Uint32BufferAttribute extends BufferAttribute {

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Uint32Array( array as ArrayLike<number> ), itemSize, normalized );

  }

}

export class Float16BufferAttribute extends BufferAttribute {

  declare readonly isFloat16BufferAttribute: true;

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Uint16Array( array as ArrayLike<number> ), itemSize, normalized );

    ( this as { isFloat16BufferAttribute: boolean } ).isFloat16BufferAttribute = true;

  }

  override getX( index: number ): number {

    let x = fromHalfFloat( this.array[ index * this.itemSize ]! );

    if ( this.normalized ) x = denormalize( x, this.array as NormalizableArray );

    return x;

  }

  override setX( index: number, x: number ): this {

    if ( this.normalized ) x = normalize( x, this.array as NormalizableArray );

    this.array[ index * this.itemSize ] = toHalfFloat( x );

    return this;

  }

  override getY( index: number ): number {

    let y = fromHalfFloat( this.array[ index * this.itemSize + 1 ]! );

    if ( this.normalized ) y = denormalize( y, this.array as NormalizableArray );

    return y;

  }

  override setY( index: number, y: number ): this {

    if ( this.normalized ) y = normalize( y, this.array as NormalizableArray );

    this.array[ index * this.itemSize + 1 ] = toHalfFloat( y );

    return this;

  }

  override getZ( index: number ): number {

    let z = fromHalfFloat( this.array[ index * this.itemSize + 2 ]! );

    if ( this.normalized ) z = denormalize( z, this.array as NormalizableArray );

    return z;

  }

  override setZ( index: number, z: number ): this {

    if ( this.normalized ) z = normalize( z, this.array as NormalizableArray );

    this.array[ index * this.itemSize + 2 ] = toHalfFloat( z );

    return this;

  }

  override getW( index: number ): number {

    let w = fromHalfFloat( this.array[ index * this.itemSize + 3 ]! );

    if ( this.normalized ) w = denormalize( w, this.array as NormalizableArray );

    return w;

  }

  override setW( index: number, w: number ): this {

    if ( this.normalized ) w = normalize( w, this.array as NormalizableArray );

    this.array[ index * this.itemSize + 3 ] = toHalfFloat( w );

    return this;

  }

  override setXY( index: number, x: number, y: number ): this {

    index *= this.itemSize;

    if ( this.normalized ) {

      x = normalize( x, this.array as NormalizableArray );
      y = normalize( y, this.array as NormalizableArray );

    }

    this.array[ index + 0 ] = toHalfFloat( x );
    this.array[ index + 1 ] = toHalfFloat( y );

    return this;

  }

  override setXYZ( index: number, x: number, y: number, z: number ): this {

    index *= this.itemSize;

    if ( this.normalized ) {

      x = normalize( x, this.array as NormalizableArray );
      y = normalize( y, this.array as NormalizableArray );
      z = normalize( z, this.array as NormalizableArray );

    }

    this.array[ index + 0 ] = toHalfFloat( x );
    this.array[ index + 1 ] = toHalfFloat( y );
    this.array[ index + 2 ] = toHalfFloat( z );

    return this;

  }

  override setXYZW( index: number, x: number, y: number, z: number, w: number ): this {

    index *= this.itemSize;

    if ( this.normalized ) {

      x = normalize( x, this.array as NormalizableArray );
      y = normalize( y, this.array as NormalizableArray );
      z = normalize( z, this.array as NormalizableArray );
      w = normalize( w, this.array as NormalizableArray );

    }

    this.array[ index + 0 ] = toHalfFloat( x );
    this.array[ index + 1 ] = toHalfFloat( y );
    this.array[ index + 2 ] = toHalfFloat( z );
    this.array[ index + 3 ] = toHalfFloat( w );

    return this;

  }

}

export class Float32BufferAttribute extends BufferAttribute {

  constructor( array: ArraySource, itemSize: number, normalized?: boolean ) {

    super( new Float32Array( array as ArrayLike<number> ), itemSize, normalized );

  }

}
