// A sequence of curves treated as one curve (with optional auto-closing); behaviour-identical to three.js CurvePath.
// Translated from three.js r187 src/extras/core/CurvePath.js

import { Curve } from './Curve.ts';
import type { CurveJSON, CurveJSONData } from './Curve.ts';
import * as Curves from '../curves/Curves.ts';
import type { Vector2 } from '../../math/Vector2.ts';
import type { Vector3 } from '../../math/Vector3.ts';
import type { CurvePointLike, CurveKindLike } from '../ExtrasInterfaces.ts';

export interface CurvePathJSON extends CurveJSON {
  autoClose: boolean;
  curves: CurveJSON[];
}

// Curve classes by their `type` string, as fromJSON and closePath look them up.
const _curveClasses = Curves as unknown as Record<string, new ( ...args: any[] ) => Curve<Vector2 | Vector3>>;

export class CurvePath<TVector extends Vector2 | Vector3> extends Curve<TVector> {

  declare readonly type: string | 'CurvePath';
  declare curves: Array<Curve<TVector>>;
  declare autoClose: boolean;
  declare cacheLengths?: number[] | null; // optional for the same reason as Curve.needsUpdate

  constructor() {

    super();

    this.type = 'CurvePath';

    this.curves = [];

    this.autoClose = false;

    this.cacheLengths = null;

  }

  add( curve: Curve<TVector> ): void {

    this.curves.push( curve );

  }

  closePath(): this {

    // Add a line curve if start and end of lines are not connected
    const startPoint = this.curves[ 0 ]!.getPoint( 0 ) as CurvePointLike;
    const endPoint = this.curves[ this.curves.length - 1 ]!.getPoint( 1 ) as CurvePointLike;

    if ( ! startPoint.equals( endPoint ) ) {

      const lineType = ( startPoint.isVector2 === true ) ? 'LineCurve' : 'LineCurve3';
      this.curves.push( new _curveClasses[ lineType ]!( endPoint, startPoint ) as Curve<TVector> );

    }

    return this;

  }

  override getPoint( t: number, optionalTarget?: TVector ): TVector {

    // To get accurate point with reference to
    // entire path distance at time t,
    // following has to be done:

    // 1. Length of each sub path have to be known
    // 2. Locate and identify type of curve
    // 3. Get t for the curve
    // 4. Return curve.getPointAt(t')

    const d = t * this.getLength();
    const curveLengths = this.getCurveLengths();
    let i = 0;

    // To think about boundaries points.

    while ( i < curveLengths.length ) {

      if ( curveLengths[ i ]! >= d ) {

        const diff = curveLengths[ i ]! - d;
        const curve = this.curves[ i ]!;

        const segmentLength = curve.getLength();
        const u = segmentLength === 0 ? 0 : 1 - diff / segmentLength;

        return curve.getPointAt( u, optionalTarget );

      }

      i ++;

    }

    return null as unknown as TVector; // three returns null here, @types/three types it as TVector

    // loop where sum != 0, sum > d , sum+1 <d

  }

  override getLength(): number {

    // We cannot use the default THREE.Curve getPoint() with getLength() because in
    // THREE.Curve, getLength() depends on getPoint() but in THREE.CurvePath
    // getPoint() depends on getLength

    const lens = this.getCurveLengths();
    return lens[ lens.length - 1 ]!;

  }

  override updateArcLengths(): void {

    // cacheLengths must be recalculated.

    this.needsUpdate = true;
    this.cacheLengths = null;
    this.getCurveLengths();

  }

  getCurveLengths(): number[] {

    // Compute lengths and cache them
    // We cannot overwrite getLengths() because UtoT mapping uses it.
    // We use cache values if curves and cache array are same length

    if ( this.cacheLengths && this.cacheLengths.length === this.curves.length ) {

      return this.cacheLengths;

    }

    // Get length of sub-curve
    // Push sums into cached array

    const lengths: number[] = [];
    let sums = 0;

    for ( let i = 0, l = this.curves.length; i < l; i ++ ) {

      sums += this.curves[ i ]!.getLength();
      lengths.push( sums );

    }

    this.cacheLengths = lengths;

    return lengths;

  }

  override getSpacedPoints( divisions = 40 ): TVector[] {

    const points: TVector[] = [];

    for ( let i = 0; i <= divisions; i ++ ) {

      points.push( this.getPoint( i / divisions ) );

    }

    if ( this.autoClose ) {

      points.push( points[ 0 ]! );

    }

    return points;

  }

  override getPoints( divisions = 12 ): TVector[] {

    const points: TVector[] = [];
    let last: CurvePointLike | undefined;

    for ( let i = 0, curves = this.curves; i < curves.length; i ++ ) {

      const curve = curves[ i ]! as Curve<TVector> & CurveKindLike;
      const resolution = curve.isEllipseCurve ? divisions * 2
        : ( curve.isLineCurve || curve.isLineCurve3 ) ? 1
          : curve.isSplineCurve ? divisions * curve.points!.length
            : divisions;

      const pts = curve.getPoints( resolution );

      for ( let j = 0; j < pts.length; j ++ ) {

        const point = pts[ j ]!;

        if ( last && last.equals( point as CurvePointLike ) ) continue; // ensures no consecutive points are duplicates

        points.push( point );
        last = point as CurvePointLike;

      }

    }

    if ( this.autoClose && points.length > 1 && ! ( points[ points.length - 1 ] as CurvePointLike ).equals( points[ 0 ] as CurvePointLike ) ) {

      points.push( points[ 0 ]! );

    }

    return points;

  }

  override copy( source: CurvePath<TVector> ): this {

    super.copy( source );

    this.curves = [];

    for ( let i = 0, l = source.curves.length; i < l; i ++ ) {

      const curve = source.curves[ i ]!;

      this.curves.push( curve.clone() );

    }

    this.autoClose = source.autoClose;

    this.cacheLengths = null;

    return this;

  }

  override toJSON(): CurvePathJSON {

    const data = super.toJSON() as CurvePathJSON;

    data.autoClose = this.autoClose;
    data.curves = [];

    for ( let i = 0, l = this.curves.length; i < l; i ++ ) {

      const curve = this.curves[ i ]!;
      data.curves.push( curve.toJSON() );

    }

    return data;

  }

  override fromJSON( json: CurvePathJSON & CurveJSONData ): this {

    super.fromJSON( json );

    this.autoClose = json.autoClose;
    this.curves = [];

    for ( let i = 0, l = json.curves.length; i < l; i ++ ) {

      const curve = json.curves[ i ]!;
      this.curves.push( new _curveClasses[ curve.type ]!().fromJSON( curve ) as Curve<TVector> );

    }

    this.cacheLengths = null;

    return this;

  }

}
