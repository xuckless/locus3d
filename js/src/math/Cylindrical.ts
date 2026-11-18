// Cylindrical coordinates (radius, theta azimuth around Y, y height); behaviour-identical to three.js Cylindrical.
// Translated from three.js r187 src/math/Cylindrical.js

import type { Vector3 } from './Vector3.ts';

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Cylindrical {
  radius: number;
  theta: number;
  y: number;
}

export class Cylindrical {

  constructor( radius = 1, theta = 0, y = 0 ) {

    this.radius = radius;

    this.theta = theta;

    this.y = y;

  }

  set( radius: number, theta: number, y: number ) {

    this.radius = radius;
    this.theta = theta;
    this.y = y;

    return this;

  }

  copy( other: Cylindrical ) {

    this.radius = other.radius;
    this.theta = other.theta;
    this.y = other.y;

    return this;

  }

  setFromVector3( v: Vector3 ) {

    return this.setFromCartesianCoords( v.x, v.y, v.z );

  }

  setFromCartesianCoords( x: number, y: number, z: number ) {

    this.radius = Math.sqrt( x * x + z * z );
    this.theta = Math.atan2( x, z );
    this.y = y;

    return this;

  }

  clone() {

    return new ( this.constructor as new () => this )().copy( this );

  }

}
