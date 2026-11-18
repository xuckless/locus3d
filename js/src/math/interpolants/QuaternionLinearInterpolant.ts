// Quaternion slerp keyframe interpolant; behaviour-identical to three.js QuaternionLinearInterpolant.
// Translated from three.js r187 src/math/interpolants/QuaternionLinearInterpolant.js

import { Interpolant } from '../Interpolant.ts';
import type { TypedArray } from '../MathInterfaces.ts';
import { Quaternion } from '../Quaternion.ts';

export class QuaternionLinearInterpolant extends Interpolant {

  constructor( parameterPositions: TypedArray, sampleValues: TypedArray, sampleSize: number, resultBuffer?: TypedArray ) {

    super( parameterPositions, sampleValues, sampleSize, resultBuffer );

  }

  override interpolate_( i1: number, t0: number, t: number, t1: number ) {

    const result = this.resultBuffer,
      values = this.sampleValues,
      stride = this.valueSize,

      alpha = ( t - t0 ) / ( t1 - t0 );

    let offset = i1 * stride;

    for ( let end = offset + stride; offset !== end; offset += 4 ) {

      Quaternion.slerpFlat( result, 0, values, offset - stride, values, offset, alpha );

    }

    return result;

  }

}
