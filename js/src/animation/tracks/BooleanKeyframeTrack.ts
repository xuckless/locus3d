// Keyframe bool track (discrete only); behaviour-identical to three.js BooleanKeyframeTrack.
// Translated from three.js r187 src/animation/tracks/BooleanKeyframeTrack.js

import { InterpolateDiscrete } from '../../constants.ts';
import { KeyframeTrack } from '../KeyframeTrack.ts';

export class BooleanKeyframeTrack extends KeyframeTrack {

  constructor( name: string, times: ArrayLike<number>, values: ArrayLike<boolean> ) {

    super( name, times, values );

  }

}

BooleanKeyframeTrack.prototype.ValueTypeName = 'bool';

BooleanKeyframeTrack.prototype.ValueBufferType = Array;

BooleanKeyframeTrack.prototype.DefaultInterpolation = InterpolateDiscrete;
( BooleanKeyframeTrack.prototype as unknown as Record<string, unknown> ).InterpolantFactoryMethodLinear = undefined;
( BooleanKeyframeTrack.prototype as unknown as Record<string, unknown> ).InterpolantFactoryMethodSmooth = undefined;
