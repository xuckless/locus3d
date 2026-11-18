// Step interpolant: holds the previous keyframe value; behaviour-identical to three.js DiscreteInterpolant.
// Translated from three.js r187 src/math/interpolants/DiscreteInterpolant.js

import { Interpolant } from '../Interpolant.ts';
import type { TypedArray } from '../MathInterfaces.ts';

export class DiscreteInterpolant extends Interpolant {

  constructor( parameterPositions: TypedArray, sampleValues: TypedArray, sampleSize: number, resultBuffer?: TypedArray ) {

    super( parameterPositions, sampleValues, sampleSize, resultBuffer );

  }

  override interpolate_( i1: number ) {

    return this.copySampleValue_( i1 - 1 );

  }

}
