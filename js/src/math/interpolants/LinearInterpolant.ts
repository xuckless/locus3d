// Piecewise-linear keyframe interpolant; behaviour-identical to three.js LinearInterpolant.
// Translated from three.js r187 src/math/interpolants/LinearInterpolant.js

import { Interpolant } from '../Interpolant.ts';
import type { TypedArray } from '../MathInterfaces.ts';

export class LinearInterpolant extends Interpolant {

  constructor( parameterPositions: TypedArray, sampleValues: TypedArray, sampleSize: number, resultBuffer?: TypedArray ) {

    super( parameterPositions, sampleValues, sampleSize, resultBuffer );

  }

  override interpolate_( i1: number, t0: number, t: number, t1: number ) {

    const result = this.resultBuffer,
      values = this.sampleValues,
      stride = this.valueSize,

      offset1 = i1 * stride,
      offset0 = offset1 - stride,

      weight1 = ( t - t0 ) / ( t1 - t0 ),
      weight0 = 1 - weight1;

    for ( let i = 0; i !== stride; ++ i ) {

      result[ i ] =
          values[ offset0 + i ]! * weight0 +
          values[ offset1 + i ]! * weight1;

    }

    return result;

  }

}
