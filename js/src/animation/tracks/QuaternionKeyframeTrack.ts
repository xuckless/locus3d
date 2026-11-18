// Keyframe quaternion track (spherical linear interpolation); behaviour-identical to three.js QuaternionKeyframeTrack.
// Translated from three.js r187 src/animation/tracks/QuaternionKeyframeTrack.js

import { KeyframeTrack } from '../KeyframeTrack.ts';
import type { InterpolationModes } from '../AnimationInterfaces.ts';
import type { TypedArray } from '../../math/MathInterfaces.ts';
import { QuaternionLinearInterpolant } from '../../math/interpolants/QuaternionLinearInterpolant.ts';

export class QuaternionKeyframeTrack extends KeyframeTrack {

  constructor( name: string, times: ArrayLike<number>, values: ArrayLike<number>, interpolation?: InterpolationModes ) {

    super( name, times, values, interpolation );

  }

  override InterpolantFactoryMethodLinear( result?: TypedArray ): QuaternionLinearInterpolant {

    return new QuaternionLinearInterpolant( this.times as TypedArray, this.values as TypedArray, this.getValueSize(), result );

  }

}

QuaternionKeyframeTrack.prototype.ValueTypeName = 'quaternion';
// ValueBufferType is inherited
// DefaultInterpolation is inherited;
( QuaternionKeyframeTrack.prototype as unknown as Record<string, unknown> ).InterpolantFactoryMethodSmooth = undefined;
