// 2D cubic Bezier curve; behaviour-identical to three.js CubicBezierCurve.
// Translated from three.js r187 src/extras/curves/CubicBezierCurve.js

import { Curve } from '../core/Curve.ts';
import type { CurveJSON, CurveJSONData } from '../core/Curve.ts';
import { CubicBezier } from '../core/Interpolations.ts';
import { Vector2 } from '../../math/Vector2.ts';

export class CubicBezierCurve extends Curve<Vector2> {

  declare readonly isCubicBezierCurve: true;
  declare readonly type: string | 'CubicBezierCurve';
  declare v0: Vector2;
  declare v1: Vector2;
  declare v2: Vector2;
  declare v3: Vector2;

  constructor( v0 = new Vector2(), v1 = new Vector2(), v2 = new Vector2(), v3 = new Vector2() ) {

    super();

    this.isCubicBezierCurve = true;

    this.type = 'CubicBezierCurve';

    this.v0 = v0;

    this.v1 = v1;

    this.v2 = v2;

    this.v3 = v3;

  }

  override getPoint( t: number, optionalTarget = new Vector2() ): Vector2 {

    const point = optionalTarget;

    const v0 = this.v0, v1 = this.v1, v2 = this.v2, v3 = this.v3;

    point.set(
      CubicBezier( t, v0.x, v1.x, v2.x, v3.x ),
      CubicBezier( t, v0.y, v1.y, v2.y, v3.y )
    );

    return point;

  }

  override copy( source: CubicBezierCurve ): this {

    super.copy( source );

    this.v0.copy( source.v0 );
    this.v1.copy( source.v1 );
    this.v2.copy( source.v2 );
    this.v3.copy( source.v3 );

    return this;

  }

  override toJSON(): CurveJSON {

    const data = super.toJSON() as CurveJSONData;

    data.v0 = this.v0.toArray();
    data.v1 = this.v1.toArray();
    data.v2 = this.v2.toArray();
    data.v3 = this.v3.toArray();

    return data;

  }

  override fromJSON( json: CurveJSONData ): this {

    super.fromJSON( json );

    this.v0.fromArray( json.v0 );
    this.v1.fromArray( json.v1 );
    this.v2.fromArray( json.v2 );
    this.v3.fromArray( json.v3 );

    return this;

  }

}
