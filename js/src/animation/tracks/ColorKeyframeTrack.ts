// Keyframe color track; behaviour-identical to three.js ColorKeyframeTrack.
// Translated from three.js r187 src/animation/tracks/ColorKeyframeTrack.js

import { KeyframeTrack } from '../KeyframeTrack.ts';
import type { InterpolationModes } from '../AnimationInterfaces.ts';

export class ColorKeyframeTrack extends KeyframeTrack {

  constructor( name: string, times: ArrayLike<number>, values: ArrayLike<number>, interpolation?: InterpolationModes ) {

    super( name, times, values, interpolation );

  }

}

ColorKeyframeTrack.prototype.ValueTypeName = 'color';
// ValueBufferType is inherited
// DefaultInterpolation is inherited
