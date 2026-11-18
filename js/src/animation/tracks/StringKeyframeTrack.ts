// Keyframe string track (discrete only); behaviour-identical to three.js StringKeyframeTrack.
// Translated from three.js r187 src/animation/tracks/StringKeyframeTrack.js

import { InterpolateDiscrete } from '../../constants.ts';
import { KeyframeTrack } from '../KeyframeTrack.ts';

export class StringKeyframeTrack extends KeyframeTrack {

  constructor( name: string, times: ArrayLike<number>, values: ArrayLike<string> ) {

    super( name, times, values );

  }

}

StringKeyframeTrack.prototype.ValueTypeName = 'string';

StringKeyframeTrack.prototype.ValueBufferType = Array;

StringKeyframeTrack.prototype.DefaultInterpolation = InterpolateDiscrete;
( StringKeyframeTrack.prototype as unknown as Record<string, unknown> ).InterpolantFactoryMethodLinear = undefined;
( StringKeyframeTrack.prototype as unknown as Record<string, unknown> ).InterpolantFactoryMethodSmooth = undefined;
