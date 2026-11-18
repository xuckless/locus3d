// Spherical coordinates (radius, phi polar angle from +Y, theta azimuth around Y); behaviour-identical to three.js Spherical.
// Translated from three.js r187 src/math/Spherical.js

import { clamp } from './MathUtils.ts';
import type { Vector3 } from './Vector3.ts';

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Spherical {
  radius: number;
  phi: number;
  theta: number;
}

export class Spherical {

  constructor( radius = 1, phi = 0, theta = 0 ) {

    this.radius = radius;

    this.phi = phi;

    this.theta = theta;

  }

  set( radius: number, phi: number, theta: number ) {

    this.radius = radius;
    this.phi = phi;
    this.theta = theta;

    return this;

  }

  copy( other: Spherical ) {

    this.radius = other.radius;
    this.phi = other.phi;
    this.theta = other.theta;

    return this;

  }

  makeSafe() {

    const EPS = 0.000001;
    this.phi = clamp( this.phi, EPS, Math.PI - EPS );

    return this;

  }

  setFromVector3( v: Vector3 ) {

    return this.setFromCartesianCoords( v.x, v.y, v.z );

  }

  setFromCartesianCoords( x: number, y: number, z: number ) {

    this.radius = Math.sqrt( x * x + y * y + z * z );

    if ( this.radius === 0 ) {

      this.theta = 0;
      this.phi = 0;

    } else {

      this.theta = Math.atan2( x, z );
      this.phi = Math.acos( clamp( y / this.radius, - 1, 1 ) );

    }

    return this;

  }

  clone() {

    return new ( this.constructor as new () => this )().copy( this );

  }

}
