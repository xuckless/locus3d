// Line segment between two points; behaviour-identical to three.js Line3.
// Translated from three.js r187 src/math/Line3.js

import { Vector3 } from './Vector3.ts';
import { clamp } from './MathUtils.ts';
import type { Matrix4 } from './Matrix4.ts';

const _startP = /*@__PURE__*/ new Vector3();
const _startEnd = /*@__PURE__*/ new Vector3();

const _d1 = /*@__PURE__*/ new Vector3();
const _d2 = /*@__PURE__*/ new Vector3();
const _r = /*@__PURE__*/ new Vector3();
const _c1 = /*@__PURE__*/ new Vector3();
const _c2 = /*@__PURE__*/ new Vector3();

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Line3 {
  start: Vector3;
  end: Vector3;
}

export class Line3 {

  constructor( start = new Vector3(), end = new Vector3() ) {

    this.start = start;

    this.end = end;

  }

  set( start: Vector3, end: Vector3 ) {

    this.start.copy( start );
    this.end.copy( end );

    return this;

  }

  copy( line: Line3 ) {

    this.start.copy( line.start );
    this.end.copy( line.end );

    return this;

  }

  getCenter( target: Vector3 ) {

    return target.addVectors( this.start, this.end ).multiplyScalar( 0.5 );

  }

  delta( target: Vector3 ) {

    return target.subVectors( this.end, this.start );

  }

  distanceSq() {

    return this.start.distanceToSquared( this.end );

  }

  distance() {

    return this.start.distanceTo( this.end );

  }

  at( t: number, target: Vector3 ) {

    return this.delta( target ).multiplyScalar( t ).add( this.start );

  }

  closestPointToPointParameter( point: Vector3, clampToLine?: boolean ) {

    _startP.subVectors( point, this.start );
    _startEnd.subVectors( this.end, this.start );

    const startEnd2 = _startEnd.dot( _startEnd );

    if ( startEnd2 === 0 ) return 0;

    const startEnd_startP = _startEnd.dot( _startP );

    let t = startEnd_startP / startEnd2;

    if ( clampToLine ) {

      t = clamp( t, 0, 1 );

    }

    return t;

  }

  closestPointToPoint( point: Vector3, clampToLine: boolean, target: Vector3 ) {

    const t = this.closestPointToPointParameter( point, clampToLine );

    return this.delta( target ).multiplyScalar( t ).add( this.start );

  }

  distanceSqToLine3( line: Line3, c1 = _c1, c2 = _c2 ) {

    // from Real-Time Collision Detection by Christer Ericson, chapter 5.1.9

    // Computes closest points C1 and C2 of S1(s)=P1+s*(Q1-P1) and
    // S2(t)=P2+t*(Q2-P2), returning s and t. Function result is squared
    // distance between between S1(s) and S2(t)

    const EPSILON = 1e-8 * 1e-8; // must be squared since we compare squared length
    let s: number, t: number;

    const p1 = this.start;
    const p2 = line.start;
    const q1 = this.end;
    const q2 = line.end;

    _d1.subVectors( q1, p1 ); // Direction vector of segment S1
    _d2.subVectors( q2, p2 ); // Direction vector of segment S2
    _r.subVectors( p1, p2 );

    const a = _d1.dot( _d1 ); // Squared length of segment S1, always nonnegative
    const e = _d2.dot( _d2 ); // Squared length of segment S2, always nonnegative
    const f = _d2.dot( _r );

    // Check if either or both segments degenerate into points

    if ( a <= EPSILON && e <= EPSILON ) {

      // Both segments degenerate into points

      c1.copy( p1 );
      c2.copy( p2 );

      return c1.distanceToSquared( c2 );

    }

    if ( a <= EPSILON ) {

      // First segment degenerates into a point

      s = 0;
      t = f / e; // s = 0 => t = (b*s + f) / e = f / e
      t = clamp( t, 0, 1 );

    } else {

      const c = _d1.dot( _r );

      if ( e <= EPSILON ) {

        // Second segment degenerates into a point

        t = 0;
        s = clamp( - c / a, 0, 1 ); // t = 0 => s = (b*t - c) / a = -c / a

      } else {

        // The general nondegenerate case starts here

        const b = _d1.dot( _d2 );
        const denom = a * e - b * b; // Always nonnegative

        // If segments not parallel, compute closest point on L1 to L2 and
        // clamp to segment S1. Else pick arbitrary s (here 0)

        if ( denom !== 0 ) {

          s = clamp( ( b * f - c * e ) / denom, 0, 1 );

        } else {

          s = 0;

        }

        // Compute point on L2 closest to S1(s) using
        // t = Dot((P1 + D1*s) - P2,D2) / Dot(D2,D2) = (b*s + f) / e

        t = ( b * s + f ) / e;

        // If t in [0,1] done. Else clamp t, recompute s for the new value
        // of t using s = Dot((P2 + D2*t) - P1,D1) / Dot(D1,D1)= (t*b - c) / a
        // and clamp s to [0, 1]

        if ( t < 0 ) {

          t = 0.;
          s = clamp( - c / a, 0, 1 );

        } else if ( t > 1 ) {

          t = 1;
          s = clamp( ( b - c ) / a, 0, 1 );

        }

      }

    }

    c1.copy( p1 ).addScaledVector( _d1, s );
    c2.copy( p2 ).addScaledVector( _d2, t );

    return c1.distanceToSquared( c2 );

  }

  applyMatrix4( matrix: Matrix4 ) {

    this.start.applyMatrix4( matrix );
    this.end.applyMatrix4( matrix );

    return this;

  }

  equals( line: Line3 ) {

    return line.start.equals( this.start ) && line.end.equals( this.end );

  }

  clone() {

    return new ( this.constructor as new () => this )().copy( this );

  }

}
