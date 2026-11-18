// Euler angles (x, y, z, order) with an onChange hook; behaviour-identical to three.js Euler.
// Translated from three.js r187 src/math/Euler.js

import { Quaternion } from './Quaternion.ts';
import { Matrix4 } from './Matrix4.ts';
import { clamp } from './MathUtils.ts';
import { warn } from '../utils.ts';
import type { Vector3Like } from './Vector3.ts';

export type EulerOrder = 'XYZ' | 'YXZ' | 'ZXY' | 'ZYX' | 'YZX' | 'XZY';
export type EulerTuple = [x: number, y: number, z: number, order?: EulerOrder];

const _matrix = /*@__PURE__*/ new Matrix4();
const _quaternion = /*@__PURE__*/ new Quaternion();

export class Euler {

  declare readonly isEuler: true;
  declare _x: number;
  declare _y: number;
  declare _z: number;
  declare _order: EulerOrder;
  declare static DEFAULT_ORDER: 'XYZ';

  constructor( x = 0, y = 0, z = 0, order: EulerOrder = Euler.DEFAULT_ORDER ) {

    this.isEuler = true;

    this._x = x;
    this._y = y;
    this._z = z;
    this._order = order;

  }

  get x() {

    return this._x;

  }

  set x( value: number ) {

    this._x = value;
    this._onChangeCallback();

  }

  get y() {

    return this._y;

  }

  set y( value: number ) {

    this._y = value;
    this._onChangeCallback();

  }

  get z() {

    return this._z;

  }

  set z( value: number ) {

    this._z = value;
    this._onChangeCallback();

  }

  get order(): EulerOrder {

    return this._order;

  }

  set order( value: EulerOrder ) {

    this._order = value;
    this._onChangeCallback();

  }

  set( x: number, y: number, z: number, order: EulerOrder = this._order ) {

    this._x = x;
    this._y = y;
    this._z = z;
    this._order = order;

    this._onChangeCallback();

    return this;

  }

  clone() {

    return new ( this.constructor as new ( x: number, y: number, z: number, order: EulerOrder ) => this )( this._x, this._y, this._z, this._order );

  }

  copy( euler: Euler ) {

    this._x = euler._x;
    this._y = euler._y;
    this._z = euler._z;
    this._order = euler._order;

    this._onChangeCallback();

    return this;

  }

  setFromRotationMatrix( m: Matrix4, order: EulerOrder = this._order, update = true ) {

    const te = m.elements;
    const m11 = te[ 0 ], m12 = te[ 4 ], m13 = te[ 8 ];
    const m21 = te[ 1 ], m22 = te[ 5 ], m23 = te[ 9 ];
    const m31 = te[ 2 ], m32 = te[ 6 ], m33 = te[ 10 ];

    switch ( order ) {

      case 'XYZ':

        this._y = Math.asin( clamp( m13, - 1, 1 ) );

        if ( Math.abs( m13 ) < 0.9999999 ) {

          this._x = Math.atan2( - m23, m33 );
          this._z = Math.atan2( - m12, m11 );

        } else {

          this._x = Math.atan2( m32, m22 );
          this._z = 0;

        }

        break;

      case 'YXZ':

        this._x = Math.asin( - clamp( m23, - 1, 1 ) );

        if ( Math.abs( m23 ) < 0.9999999 ) {

          this._y = Math.atan2( m13, m33 );
          this._z = Math.atan2( m21, m22 );

        } else {

          this._y = Math.atan2( - m31, m11 );
          this._z = 0;

        }

        break;

      case 'ZXY':

        this._x = Math.asin( clamp( m32, - 1, 1 ) );

        if ( Math.abs( m32 ) < 0.9999999 ) {

          this._y = Math.atan2( - m31, m33 );
          this._z = Math.atan2( - m12, m22 );

        } else {

          this._y = 0;
          this._z = Math.atan2( m21, m11 );

        }

        break;

      case 'ZYX':

        this._y = Math.asin( - clamp( m31, - 1, 1 ) );

        if ( Math.abs( m31 ) < 0.9999999 ) {

          this._x = Math.atan2( m32, m33 );
          this._z = Math.atan2( m21, m11 );

        } else {

          this._x = 0;
          this._z = Math.atan2( - m12, m22 );

        }

        break;

      case 'YZX':

        this._z = Math.asin( clamp( m21, - 1, 1 ) );

        if ( Math.abs( m21 ) < 0.9999999 ) {

          this._x = Math.atan2( - m23, m22 );
          this._y = Math.atan2( - m31, m11 );

        } else {

          this._x = 0;
          this._y = Math.atan2( m13, m33 );

        }

        break;

      case 'XZY':

        this._z = Math.asin( - clamp( m12, - 1, 1 ) );

        if ( Math.abs( m12 ) < 0.9999999 ) {

          this._x = Math.atan2( m32, m22 );
          this._y = Math.atan2( m13, m11 );

        } else {

          this._x = Math.atan2( - m23, m33 );
          this._y = 0;

        }

        break;

      default:

        warn( 'Euler: .setFromRotationMatrix() encountered an unknown order: ' + order );

    }

    this._order = order;

    if ( update === true ) this._onChangeCallback();

    return this;

  }

  setFromQuaternion( q: Quaternion, order?: EulerOrder, update?: boolean ) {

    _matrix.makeRotationFromQuaternion( q );

    return this.setFromRotationMatrix( _matrix, order, update );

  }

  setFromVector3( v: Vector3Like, order: EulerOrder = this._order ) {

    return this.set( v.x, v.y, v.z, order );

  }

  reorder( newOrder: EulerOrder ) {

    _quaternion.setFromEuler( this );

    return this.setFromQuaternion( _quaternion, newOrder );

  }

  equals( euler: Euler ) {

    return ( euler._x === this._x ) && ( euler._y === this._y ) && ( euler._z === this._z ) && ( euler._order === this._order );

  }

  fromArray( array: EulerTuple ) {

    this._x = array[ 0 ];
    this._y = array[ 1 ];
    this._z = array[ 2 ];
    if ( array[ 3 ] !== undefined ) this._order = array[ 3 ];

    this._onChangeCallback();

    return this;

  }

  toArray( array: Partial<EulerTuple> = [], offset = 0 ): EulerTuple {

    const out = array as { [index: number]: number | string };

    out[ offset ] = this._x;
    out[ offset + 1 ] = this._y;
    out[ offset + 2 ] = this._z;
    out[ offset + 3 ] = this._order;

    return array as EulerTuple;

  }

  _onChange( callback: () => void ) {

    this._onChangeCallback = callback;

    return this;

  }

  _onChangeCallback() {}

  *[ Symbol.iterator ](): Generator<string | number, void> {

    yield this._x;
    yield this._y;
    yield this._z;
    yield this._order;

  }

}

Euler.DEFAULT_ORDER = 'XYZ';
