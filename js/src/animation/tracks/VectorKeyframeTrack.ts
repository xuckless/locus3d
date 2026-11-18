// Keyframe vector track; behaviour-identical to three.js VectorKeyframeTrack.
// Translated from three.js r187 src/animation/tracks/VectorKeyframeTrack.js

import { KeyframeTrack } from '../KeyframeTrack.ts';
import type { InterpolationModes } from '../AnimationInterfaces.ts';

export class VectorKeyframeTrack extends KeyframeTrack {

  constructor( name: string, times: ArrayLike<number>, values: ArrayLike<number>, interpolation?: InterpolationModes ) {

    super( name, times, values, interpolation );

  }

}

VectorKeyframeTrack.prototype.ValueTypeName = 'vector';
// ValueBufferType is inherited
// DefaultInterpolation is inherited
