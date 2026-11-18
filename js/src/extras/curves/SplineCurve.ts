// 2D Catmull-Rom spline through points; behaviour-identical to three.js SplineCurve.
// Translated from three.js r187 src/extras/curves/SplineCurve.js

import { Curve } from '../core/Curve.ts';
import type { CurveJSON, CurveJSONData } from '../core/Curve.ts';
import { CatmullRom } from '../core/Interpolations.ts';
import { Vector2 } from '../../math/Vector2.ts';

export class SplineCurve extends Curve<Vector2> {

  declare readonly isSplineCurve: true;
  declare readonly type: string | 'SplineCurve';
  declare points: Vector2[];

  constructor( points: Vector2[] = [] ) {

    super();

    this.isSplineCurve = true;

    this.type = 'SplineCurve';

    this.points = points;

  }

  override getPoint( t: number, optionalTarget = new Vector2() ): Vector2 {

    const point = optionalTarget;

    const points = this.points;
    const p = ( points.length - 1 ) * t;

    const intPoint = Math.floor( p );
    const weight = p - intPoint;

    const p0 = points[ intPoint === 0 ? intPoint : intPoint - 1 ]!;
    const p1 = points[ intPoint ]!;
    const p2 = points[ intPoint > points.length - 2 ? points.length - 1 : intPoint + 1 ]!;
    const p3 = points[ intPoint > points.length - 3 ? points.length - 1 : intPoint + 2 ]!;

    point.set(
      CatmullRom( weight, p0.x, p1.x, p2.x, p3.x ),
      CatmullRom( weight, p0.y, p1.y, p2.y, p3.y )
    );

    return point;

  }

  override copy( source: SplineCurve ): this {

    super.copy( source );

    this.points = [];

    for ( let i = 0, l = source.points.length; i < l; i ++ ) {

      const point = source.points[ i ]!;

      this.points.push( point.clone() );

    }

    return this;

  }

  override toJSON(): CurveJSON {

    const data = super.toJSON() as CurveJSONData;

    data.points = [];

    for ( let i = 0, l = this.points.length; i < l; i ++ ) {

      const point = this.points[ i ]!;
      data.points.push( point.toArray() );

    }

    return data;

  }

  override fromJSON( json: CurveJSONData ): this {

    super.fromJSON( json );

    this.points = [];

    for ( let i = 0, l = json.points.length; i < l; i ++ ) {

      const point = json.points[ i ];
      this.points.push( new Vector2().fromArray( point ) );

    }

    return this;

  }

}
