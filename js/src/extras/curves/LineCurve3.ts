// 3D line segment curve; behaviour-identical to three.js LineCurve3.
// Translated from three.js r187 src/extras/curves/LineCurve3.js

import { Vector3 } from '../../math/Vector3.ts';
import { Curve } from '../core/Curve.ts';
import type { CurveJSON, CurveJSONData } from '../core/Curve.ts';

export class LineCurve3 extends Curve<Vector3> {

  declare readonly isLineCurve3: true;
  declare readonly type: string | 'LineCurve3';
  declare v1: Vector3;
  declare v2: Vector3;

  constructor( v1: Vector3 = new Vector3(), v2: Vector3 = new Vector3() ) {

    super();

    this.isLineCurve3 = true;

    this.type = 'LineCurve3';

    this.v1 = v1;

    this.v2 = v2;

  }

  override getPoint( t: number, optionalTarget = new Vector3() ): Vector3 {

    const point = optionalTarget;

    if ( t === 1 ) {

      point.copy( this.v2 );

    } else {

      point.copy( this.v2 ).sub( this.v1 );
      point.multiplyScalar( t ).add( this.v1 );

    }

    return point;

  }

  // Line curve is linear, so we can overwrite default getPointAt
  override getPointAt( u: number, optionalTarget?: Vector3 ): Vector3 {

    return this.getPoint( u, optionalTarget );

  }

  override getTangent( t: number, optionalTarget = new Vector3() ): Vector3 {

    return optionalTarget.subVectors( this.v2, this.v1 ).normalize();

  }

  override getTangentAt( u: number, optionalTarget?: Vector3 ): Vector3 {

    return this.getTangent( u, optionalTarget );

  }

  override copy( source: LineCurve3 ): this {

    super.copy( source );

    this.v1.copy( source.v1 );
    this.v2.copy( source.v2 );

    return this;

  }

  override toJSON(): CurveJSON {

    const data = super.toJSON() as CurveJSONData;

    data.v1 = this.v1.toArray();
    data.v2 = this.v2.toArray();

    return data;

  }

  override fromJSON( json: CurveJSONData ): this {

    super.fromJSON( json );

    this.v1.fromArray( json.v1 );
    this.v2.fromArray( json.v2 );

    return this;

  }

}
