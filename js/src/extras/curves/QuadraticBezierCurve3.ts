// 3D quadratic Bezier curve; behaviour-identical to three.js QuadraticBezierCurve3.
// Translated from three.js r187 src/extras/curves/QuadraticBezierCurve3.js

import { Curve } from '../core/Curve.ts';
import type { CurveJSON, CurveJSONData } from '../core/Curve.ts';
import { QuadraticBezier } from '../core/Interpolations.ts';
import { Vector3 } from '../../math/Vector3.ts';

export class QuadraticBezierCurve3 extends Curve<Vector3> {

  declare readonly isQuadraticBezierCurve3: true;
  declare readonly type: string | 'QuadraticBezierCurve3';
  declare v0: Vector3;
  declare v1: Vector3;
  declare v2: Vector3;

  constructor( v0: Vector3 = new Vector3(), v1: Vector3 = new Vector3(), v2: Vector3 = new Vector3() ) {

    super();

    this.isQuadraticBezierCurve3 = true;

    this.type = 'QuadraticBezierCurve3';

    this.v0 = v0;

    this.v1 = v1;

    this.v2 = v2;

  }

  override getPoint( t: number, optionalTarget = new Vector3() ): Vector3 {

    const point = optionalTarget;

    const v0 = this.v0, v1 = this.v1, v2 = this.v2;

    point.set(
      QuadraticBezier( t, v0.x, v1.x, v2.x ),
      QuadraticBezier( t, v0.y, v1.y, v2.y ),
      QuadraticBezier( t, v0.z, v1.z, v2.z )
    );

    return point;

  }

  override copy( source: QuadraticBezierCurve3 ): this {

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
