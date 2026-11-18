// 2D quadratic Bezier curve; behaviour-identical to three.js QuadraticBezierCurve.
// Translated from three.js r187 src/extras/curves/QuadraticBezierCurve.js

import { Curve } from '../core/Curve.ts';
import type { CurveJSON, CurveJSONData } from '../core/Curve.ts';
import { QuadraticBezier } from '../core/Interpolations.ts';
import { Vector2 } from '../../math/Vector2.ts';

export class QuadraticBezierCurve extends Curve<Vector2> {

  declare readonly isQuadraticBezierCurve: true;
  declare readonly type: string | 'QuadraticBezierCurve';
  declare v0: Vector2;
  declare v1: Vector2;
  declare v2: Vector2;

  constructor( v0: Vector2 = new Vector2(), v1: Vector2 = new Vector2(), v2: Vector2 = new Vector2() ) {

    super();

    this.isQuadraticBezierCurve = true;

    this.type = 'QuadraticBezierCurve';

    this.v0 = v0;

    this.v1 = v1;

    this.v2 = v2;

  }

  override getPoint( t: number, optionalTarget = new Vector2() ): Vector2 {

    const point = optionalTarget;

    const v0 = this.v0, v1 = this.v1, v2 = this.v2;

    point.set(
      QuadraticBezier( t, v0.x, v1.x, v2.x ),
      QuadraticBezier( t, v0.y, v1.y, v2.y )
    );

    return point;

  }

  override copy( source: QuadraticBezierCurve ): this {

    super.copy( source );

    this.v0.copy( source.v0 );
    this.v1.copy( source.v1 );
    this.v2.copy( source.v2 );

    return this;

  }

  override toJSON(): CurveJSON {

    const data = super.toJSON() as CurveJSONData;

    data.v0 = this.v0.toArray();
    data.v1 = this.v1.toArray();
    data.v2 = this.v2.toArray();

    return data;

  }

  override fromJSON( json: CurveJSONData ): this {

    super.fromJSON( json );

    this.v0.fromArray( json.v0 );
    this.v1.fromArray( json.v1 );
    this.v2.fromArray( json.v2 );

    return this;

  }

}
