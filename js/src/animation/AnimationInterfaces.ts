// Minimal structural shapes of out-of-scope Three classes (and constant unions) that animation code accepts (no runtime imports, no cycles).

import type {
  AdditiveAnimationBlendMode,
  InterpolateBezier,
  InterpolateDiscrete,
  InterpolateLinear,
  InterpolateSmooth,
  NormalAnimationBlendMode,
} from '../constants.ts';
import type { Vector3 } from '../math/Vector3.ts';
import type { AnimationClip } from './AnimationClip.ts';

/** The interpolation constants KeyframeTrack accepts (`THREE.InterpolationModes`). */
export type InterpolationModes =
  | typeof InterpolateDiscrete
  | typeof InterpolateLinear
  | typeof InterpolateSmooth
  | typeof InterpolateBezier;

/** The blend mode constants AnimationClip accepts (`THREE.AnimationBlendMode`). */
export type AnimationBlendMode = typeof NormalAnimationBlendMode | typeof AdditiveAnimationBlendMode;

/** Constructor union of the typed arrays KeyframeTrack stores times and values in. */
export type TypedArrayConstructor =
  | Int8ArrayConstructor
  | Uint8ArrayConstructor
  | Uint8ClampedArrayConstructor
  | Int16ArrayConstructor
  | Uint16ArrayConstructor
  | Int32ArrayConstructor
  | Uint32ArrayConstructor
  | Float32ArrayConstructor
  | Float64ArrayConstructor;

/** What AnimationClip's morph-target factories read from each morph target: its name (pattern `<animation>_<frame>`). */
export interface MorphTargetNamedLike {
  name: string;
}

/** A geometry `morphTargets` entry. */
export interface MorphTarget extends MorphTargetNamedLike {
  vertices: Vector3[];
}

/** What AnimationClip.findByName reads from an Object3D: its `animations`, or those of its `geometry`. */
export interface AnimationClipHolderLike {
  animations: AnimationClip[];
  geometry?: { animations: AnimationClip[] } | null | undefined;
}

/** One JSON keyframe handed to AnimationUtils.flattenJSON: a `time` and the value under `valuePropertyName`. */
export interface KeyframeJSONLike {
  time: number;
  [ valuePropertyName: string ]: any;
}

/** The value region a PropertyBinding reads from and writes to: numbers for numeric tracks, anything for string and bool tracks. */
export type BindingBuffer = Float64Array | unknown[];

/**
 * What PropertyBinding reads from a scene node (an Object3D or a Skeleton) and from the objects its track path reaches
 * (materials, textures, bones, arrays): everything is looked up by name at runtime, like three.
 */
export interface AnimatedNodeLike {
  name?: string;
  uuid?: string;
  children?: AnimatedNodeLike[];
  skeleton?: { getBoneByName( name: string ): AnimatedNodeLike | undefined; bones: AnimatedNodeLike[] };
  [ property: string ]: any;
}

/** What PropertyBinding.create and Composite read from an AnimationObjectGroup root. */
export interface AnimationObjectGroupLike {
  readonly isAnimationObjectGroup: true;
  nCachedObjects_: number;
}
