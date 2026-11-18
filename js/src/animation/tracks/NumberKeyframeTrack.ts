// Keyframe scalar number track; behaviour-identical to three.js NumberKeyframeTrack.
// Translated from three.js r187 src/animation/tracks/NumberKeyframeTrack.js

import { KeyframeTrack } from '../KeyframeTrack.ts';
import type { InterpolationModes } from '../AnimationInterfaces.ts';

export class NumberKeyframeTrack extends KeyframeTrack {

  constructor( name: string, times: ArrayLike<number>, values: ArrayLike<number>, interpolation?: InterpolationModes ) {

    super( name, times, values, interpolation );

  }

}

NumberKeyframeTrack.prototype.ValueTypeName = 'number';
// ValueBufferType is inherited
// DefaultInterpolation is inherited
