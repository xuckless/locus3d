// Two-component vector (x, y); behaviour-identical to three.js Vector2.
// Translated from three.js r187 src/math/Vector2.js

import { clamp } from './MathUtils.ts';
import type { BufferAttributeLike } from './MathInterfaces.ts';
import type { Matrix3 } from './Matrix3.ts';

export type Vector2Tuple = [x: number, y: number];

export interface Vector2Like {
  readonly x: number;
  readonly y: number;
}

// Merged declaration: the fields are typed here (not as class fields) so subclasses may redefine them as accessors.
export interface Vector2 {
  x: number;
  y: number;
  readonly isVector2: true;
}

export class Vector2 {

  static {

    ( this.prototype as { isVector2: boolean } ).isVector2 = true;

  }

  constructor( x = 0, y = 0 ) {

    this.x = x;

    this.y = y;

  }

  get width() {

    return this.x;

  }

  set width( value: number ) {

    this.x = value;

  }

  get height() {

    return this.y;

  }

  set height( value: number ) {

    this.y = value;

  }

  set( x: number, y: number ) {

    this.x = x;
    this.y = y;

    return this;

  }

  setScalar( scalar: number ) {

    this.x = scalar;
    this.y = scalar;

    return this;

  }

  setX( x: number ) {

    this.x = x;

    return this;

  }

  setY( y: number ) {

    this.y = y;

    return this;

  }

  setComponent( index: number, value: number ) {

    switch ( index ) {

      case 0: this.x = value; break;
      case 1: this.y = value; break;
      default: throw new Error( 'THREE.Vector2: index is out of range: ' + index );

    }

    return this;

  }

  getComponent( index: number ) {

    switch ( index ) {

      case 0: return this.x;
      case 1: return this.y;
      default: throw new Error( 'THREE.Vector2: index is out of range: ' + index );

    }

  }

  clone() {

    return new ( this.constructor as new ( x: number, y: number ) => this )( this.x, this.y );

  }

  copy( v: Vector2Like ) {

    this.x = v.x;
    this.y = v.y;

    return this;

  }

  add( v: Vector2Like ) {

    this.x += v.x;
    this.y += v.y;

    return this;

  }

  addScalar( s: number ) {

    this.x += s;
    this.y += s;

    return this;

  }

  addVectors( a: Vector2Like, b: Vector2Like ) {

    this.x = a.x + b.x;
    this.y = a.y + b.y;

    return this;

  }

  addScaledVector( v: Vector2Like, s: number ) {

    this.x += v.x * s;
    this.y += v.y * s;

    return this;

  }

  sub( v: Vector2Like ) {

    this.x -= v.x;
    this.y -= v.y;

    return this;

  }

  subScalar( s: number ) {

    this.x -= s;
    this.y -= s;

    return this;

  }

  subVectors( a: Vector2Like, b: Vector2Like ) {

    this.x = a.x - b.x;
    this.y = a.y - b.y;

    return this;

  }

  multiply( v: Vector2Like ) {

    this.x *= v.x;
    this.y *= v.y;

    return this;

  }

  multiplyScalar( scalar: number ) {

    this.x *= scalar;
    this.y *= scalar;

    return this;

  }

  divide( v: Vector2Like ) {

    this.x /= v.x;
    this.y /= v.y;

    return this;

  }

  divideScalar( scalar: number ) {

    return this.multiplyScalar( 1 / scalar );

  }

  applyMatrix3( m: Matrix3 ) {

    const x = this.x, y = this.y;
    const e = m.elements;

    this.x = e[ 0 ] * x + e[ 3 ] * y + e[ 6 ];
    this.y = e[ 1 ] * x + e[ 4 ] * y + e[ 7 ];

    return this;

  }

  min( v: Vector2Like ) {

    this.x = Math.min( this.x, v.x );
    this.y = Math.min( this.y, v.y );

    return this;

  }

  max( v: Vector2Like ) {

    this.x = Math.max( this.x, v.x );
    this.y = Math.max( this.y, v.y );

    return this;

  }

  clamp( min: Vector2Like, max: Vector2Like ) {

    // assumes min < max, componentwise

    this.x = clamp( this.x, min.x, max.x );
    this.y = clamp( this.y, min.y, max.y );

    return this;

  }

  clampScalar( minVal: number, maxVal: number ) {

    this.x = clamp( this.x, minVal, maxVal );
    this.y = clamp( this.y, minVal, maxVal );

    return this;

  }

  clampLength( min: number, max: number ) {

    const length = this.length();

    return this.divideScalar( length || 1 ).multiplyScalar( clamp( length, min, max ) );

  }

  floor() {

    this.x = Math.floor( this.x );
    this.y = Math.floor( this.y );

    return this;

  }

  ceil() {

    this.x = Math.ceil( this.x );
    this.y = Math.ceil( this.y );

    return this;

  }

  round() {

    this.x = Math.round( this.x );
    this.y = Math.round( this.y );

    return this;

  }

  roundToZero() {

    this.x = Math.trunc( this.x );
    this.y = Math.trunc( this.y );

    return this;

  }

  negate() {

    this.x = - this.x;
    this.y = - this.y;

    return this;

  }

  dot( v: Vector2Like ) {

    return this.x * v.x + this.y * v.y;

  }

  cross( v: Vector2Like ) {

    return this.x * v.y - this.y * v.x;

  }

  lengthSq() {

    return this.x * this.x + this.y * this.y;

  }

  length() {

    return Math.sqrt( this.x * this.x + this.y * this.y );

  }

  manhattanLength() {

    return Math.abs( this.x ) + Math.abs( this.y );

  }

  normalize() {

    return this.divideScalar( this.length() || 1 );

  }

  angle() {

    const angle = Math.atan2( - this.y, - this.x ) + Math.PI;

    return angle;

  }

  angleTo( v: Vector2 ) {

    const denominator = Math.sqrt( this.lengthSq() * v.lengthSq() );

    if ( denominator === 0 ) return Math.PI / 2;

    const theta = this.dot( v ) / denominator;

    // clamp, to handle numerical problems

    return Math.acos( clamp( theta, - 1, 1 ) );

  }

  distanceTo( v: Vector2Like ) {

    return Math.sqrt( this.distanceToSquared( v ) );

  }

  distanceToSquared( v: Vector2Like ) {

    const dx = this.x - v.x, dy = this.y - v.y;
    return dx * dx + dy * dy;

  }

  manhattanDistanceTo( v: Vector2Like ) {

    return Math.abs( this.x - v.x ) + Math.abs( this.y - v.y );

  }

  setLength( length: number ) {

    return this.normalize().multiplyScalar( length );

  }

  lerp( v: Vector2Like, alpha: number ) {

    this.x += ( v.x - this.x ) * alpha;
    this.y += ( v.y - this.y ) * alpha;

    return this;

  }

  lerpVectors( v1: Vector2Like, v2: Vector2Like, alpha: number ) {

    this.x = v1.x + ( v2.x - v1.x ) * alpha;
    this.y = v1.y + ( v2.y - v1.y ) * alpha;

    return this;

  }

  equals( v: Vector2Like ) {

    return ( ( v.x === this.x ) && ( v.y === this.y ) );

  }

  fromArray( array: ArrayLike<number>, offset = 0 ) {

    this.x = array[ offset ]!;
    this.y = array[ offset + 1 ]!;

    return this;

  }

  toArray( array?: number[], offset?: number ): number[];
  toArray( array?: Vector2Tuple, offset?: 0 ): Vector2Tuple;
  toArray( array: ArrayLike<number>, offset?: number ): ArrayLike<number>;
  toArray( array: { [index: number]: number } = [], offset = 0 ): { [index: number]: number } {

    array[ offset ] = this.x;
    array[ offset + 1 ] = this.y;

    return array;

  }

  fromBufferAttribute( attribute: BufferAttributeLike, index: number ) {

    this.x = attribute.getX( index );
    this.y = attribute.getY( index );

    return this;

  }

  rotateAround( center: Vector2Like, angle: number ) {

    const c = Math.cos( angle ), s = Math.sin( angle );

    const x = this.x - center.x;
    const y = this.y - center.y;

    this.x = x * c - y * s + center.x;
    this.y = x * s + y * c + center.y;

    return this;

  }

  random() {

    this.x = Math.random();
    this.y = Math.random();

    return this;

  }

  *[ Symbol.iterator ](): Iterator<number> {

    yield this.x;
    yield this.y;

  }

}
