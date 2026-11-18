// Abstract base of parametric curves (arc-length mapping, tangents, Frenet frames); behaviour-identical to three.js Curve.
// Translated from three.js r187 src/extras/core/Curve.js

import { clamp } from '../../math/MathUtils.ts';
import { Vector2 } from '../../math/Vector2.ts';
import { Vector3 } from '../../math/Vector3.ts';
import { Matrix4 } from '../../math/Matrix4.ts';
import { warn } from '../../utils.ts';

export interface CurveJSON {
  metadata: { version: number; type: string; generator: string };
  arcLengthDivisions: number;
  type: string;
}

/** Loose JSON shape handed to / produced by subclass toJSON / fromJSON (each curve adds its own fields). */
export type CurveJSONData = CurveJSON & Record<string, any>;

export abstract class Curve<TVector extends Vector2 | Vector3> {

  declare readonly type: string | 'Curve';
  declare arcLengthDivisions: number;
  // Always set by the constructor; optional only because @types/three omits them (keeps both type directions assignable).
  declare needsUpdate?: boolean;
  declare cacheArcLengths?: number[] | null;

  protected constructor() {

    this.type = 'Curve';

    this.arcLengthDivisions = 200;

    this.needsUpdate = false;

    this.cacheArcLengths = null;

  }

  // three's getPoint() declares no parameters (arity 0); subclasses receive ( t, optionalTarget ).
  getPoint( ..._args: [ t: number, optionalTarget?: TVector ] ): TVector {

    warn( 'Curve: .getPoint() not implemented.' );

    return undefined as unknown as TVector; // three returns undefined here


  }

  getPointAt( u: number, optionalTarget?: TVector ): TVector {

    const t = this.getUtoTmapping( u );
    return this.getPoint( t, optionalTarget );

  }

  getPoints( divisions = 5 ): TVector[] {

    const points: TVector[] = [];

    for ( let d = 0; d <= divisions; d ++ ) {

      points.push( this.getPoint( d / divisions ) );

    }

    return points;

  }

  // Get sequence of points using getPointAt( u )

  getSpacedPoints( divisions = 5 ): TVector[] {

    const points: TVector[] = [];

    for ( let d = 0; d <= divisions; d ++ ) {

      points.push( this.getPointAt( d / divisions ) );

    }

    return points;

  }

  getLength(): number {

    const lengths = this.getLengths();
    return lengths[ lengths.length - 1 ]!;

  }

  getLengths( divisions = this.arcLengthDivisions ): number[] {

    if ( this.cacheArcLengths &&
      ( this.cacheArcLengths.length === divisions + 1 ) &&
      ! this.needsUpdate ) {

      return this.cacheArcLengths;

    }

    this.needsUpdate = false;

    const cache: number[] = [];
    let current: TVector, last = this.getPoint( 0 );
    let sum = 0;

    cache.push( 0 );

    for ( let p = 1; p <= divisions; p ++ ) {

      current = this.getPoint( p / divisions );
      sum += ( current as Vector3 ).distanceTo( last as Vector3 );
      cache.push( sum );
      last = current;

    }

    this.cacheArcLengths = cache;

    return cache; // { sums: cache, sum: sum }; Sum is in the last element.

  }

  updateArcLengths(): void {

    this.needsUpdate = true;
    this.getLengths();

  }

  getUtoTmapping( u: number, distance: number | null = null ): number {

    const arcLengths = this.getLengths();

    let i = 0;
    const il = arcLengths.length;

    let targetArcLength: number; // The targeted u distance value to get

    if ( distance ) {

      targetArcLength = distance;

    } else {

      targetArcLength = u * arcLengths[ il - 1 ]!;

    }

    // binary search for the index with largest value smaller than target u distance

    let low = 0, high = il - 1, comparison: number;

    while ( low <= high ) {

      i = Math.floor( low + ( high - low ) / 2 ); // less likely to overflow, though probably not issue here, JS doesn't really have integers, all numbers are floats

      comparison = arcLengths[ i ]! - targetArcLength;

      if ( comparison < 0 ) {

        low = i + 1;

      } else if ( comparison > 0 ) {

        high = i - 1;

      } else {

        high = i;
        break;

        // DONE

      }

    }

    i = high;

    if ( arcLengths[ i ] === targetArcLength ) {

      return i / ( il - 1 );

    }

    // we could get finer grain at lengths, or use simple interpolation between two points

    const lengthBefore = arcLengths[ i ]!;
    const lengthAfter = arcLengths[ i + 1 ]!;

    const segmentLength = lengthAfter - lengthBefore;

    // determine where we are between the 'before' and 'after' points

    const segmentFraction = ( targetArcLength - lengthBefore ) / segmentLength;

    // add that fractional amount to t

    const t = ( i + segmentFraction ) / ( il - 1 );

    return t;

  }

  getTangent( t: number, optionalTarget?: TVector ): TVector {

    const delta = 0.0001;
    let t1 = t - delta;
    let t2 = t + delta;

    // Capping in case of danger

    if ( t1 < 0 ) t1 = 0;
    if ( t2 > 1 ) t2 = 1;

    const pt1 = this.getPoint( t1 );
    const pt2 = this.getPoint( t2 );

    const tangent = optionalTarget || ( ( ( pt1 as Vector2 ).isVector2 ) ? new Vector2() : new Vector3() ) as TVector;

    ( tangent as Vector3 ).copy( pt2 as Vector3 ).sub( pt1 as Vector3 ).normalize();

    return tangent;

  }

  getTangentAt( u: number, optionalTarget?: TVector ): TVector {

    const t = this.getUtoTmapping( u );
    return this.getTangent( t, optionalTarget );

  }

  computeFrenetFrames( segments: number, closed = false ): { tangents: Vector3[]; normals: Vector3[]; binormals: Vector3[] } {

    // see http://www.cs.indiana.edu/pub/techreports/TR425.pdf

    const normal = new Vector3();

    const tangents: Vector3[] = [];
    const normals: Vector3[] = [];
    const binormals: Vector3[] = [];

    const vec = new Vector3();
    const mat = new Matrix4();

    // compute the tangent vectors for each segment on the curve

    for ( let i = 0; i <= segments; i ++ ) {

      const u = i / segments;

      tangents[ i ] = this.getTangentAt( u, new Vector3() as TVector ) as Vector3;

    }

    // select an initial normal vector perpendicular to the first tangent vector,
    // and in the direction of the minimum tangent xyz component

    normals[ 0 ] = new Vector3();
    binormals[ 0 ] = new Vector3();
    let min = Number.MAX_VALUE;
    const tx = Math.abs( tangents[ 0 ]!.x );
    const ty = Math.abs( tangents[ 0 ]!.y );
    const tz = Math.abs( tangents[ 0 ]!.z );

    if ( tx <= min ) {

      min = tx;
      normal.set( 1, 0, 0 );

    }

    if ( ty <= min ) {

      min = ty;
      normal.set( 0, 1, 0 );

    }

    if ( tz <= min ) {

      normal.set( 0, 0, 1 );

    }

    vec.crossVectors( tangents[ 0 ]!, normal ).normalize();

    normals[ 0 ]!.crossVectors( tangents[ 0 ]!, vec );
    binormals[ 0 ]!.crossVectors( tangents[ 0 ]!, normals[ 0 ]! );

    // compute the slowly-varying normal and binormal vectors for each segment on the curve

    for ( let i = 1; i <= segments; i ++ ) {

      normals[ i ] = normals[ i - 1 ]!.clone();

      binormals[ i ] = binormals[ i - 1 ]!.clone();

      vec.crossVectors( tangents[ i - 1 ]!, tangents[ i ]! );

      if ( vec.length() > Number.EPSILON ) {

        vec.normalize();

        const theta = Math.acos( clamp( tangents[ i - 1 ]!.dot( tangents[ i ]! ), - 1, 1 ) ); // clamp for floating pt errors

        normals[ i ]!.applyMatrix4( mat.makeRotationAxis( vec, theta ) );

      }

      binormals[ i ]!.crossVectors( tangents[ i ]!, normals[ i ]! );

    }

    // if the curve is closed, postprocess the vectors so the first and last normal vectors are the same

    if ( closed === true ) {

      let theta = Math.acos( clamp( normals[ 0 ]!.dot( normals[ segments ]! ), - 1, 1 ) );
      theta /= segments;

      if ( tangents[ 0 ]!.dot( vec.crossVectors( normals[ 0 ]!, normals[ segments ]! ) ) > 0 ) {

        theta = - theta;

      }

      for ( let i = 1; i <= segments; i ++ ) {

        // twist a little...
        normals[ i ]!.applyMatrix4( mat.makeRotationAxis( tangents[ i ]!, theta * i ) );
        binormals[ i ]!.crossVectors( tangents[ i ]!, normals[ i ]! );

      }

    }

    return {
      tangents: tangents,
      normals: normals,
      binormals: binormals
    };

  }

  clone(): this {

    return new ( this.constructor as new () => this )().copy( this );

  }

  copy( source: Curve<TVector> ): this {

    this.arcLengthDivisions = source.arcLengthDivisions;

    this.cacheArcLengths = null;

    return this;

  }

  toJSON(): CurveJSON {

    const data = {
      metadata: {
        version: 4.7,
        type: 'Curve',
        generator: 'Curve.toJSON'
      }
    } as CurveJSON;

    data.arcLengthDivisions = this.arcLengthDivisions;
    data.type = this.type;

    return data;

  }

  fromJSON( json: CurveJSONData ): this {

    this.arcLengthDivisions = json.arcLengthDivisions;

    this.cacheArcLengths = null;

    return this;

  }

}
