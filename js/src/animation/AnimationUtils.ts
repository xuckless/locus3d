// Helpers for converting, sorting, trimming and re-basing keyframe data and clips; behaviour-identical to three.js AnimationUtils.
// Translated from three.js r187 src/animation/AnimationUtils.js

import { Quaternion } from '../math/Quaternion.ts';
import { AdditiveAnimationBlendMode } from '../constants.ts';
import { isTypedArray } from '../utils.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import type { AnimationClip } from './AnimationClip.ts';
import type { KeyframeTrackSettings } from './KeyframeTrack.ts';
import type { KeyframeJSONLike, TypedArrayConstructor } from './AnimationInterfaces.ts';

function convertArray( array: TypedArray | number[], type: TypedArrayConstructor | ArrayConstructor ): TypedArray | number[] {

  if ( ! array || array.constructor === type ) return array;

  if ( typeof ( type as TypedArrayConstructor ).BYTES_PER_ELEMENT === 'number' ) {

    return new ( type as TypedArrayConstructor )( array as unknown as number[] ); // create typed array

  }

  return Array.prototype.slice.call( array ); // create Array

}

function hasTangents( settings?: Partial<KeyframeTrackSettings> | null ): boolean {

  return settings !== undefined && settings!.inTangents !== undefined && settings!.outTangents !== undefined;

}

function getKeyframeOrder( times: Array<number> ): Array<number> {

  function compareTime( i: number, j: number ): number {

    return times[ i ]! - times[ j ]!;

  }

  const n = times.length;
  const result: number[] = new Array( n );
  for ( let i = 0; i !== n; ++ i ) result[ i ] = i;

  result.sort( compareTime );

  return result;

}

function sortedArray( values: Array<number>, stride: number, order: Array<number> ): Array<number> {

  const nValues = values.length;
  const result = new ( values.constructor as new ( length: number ) => number[] )( nValues );

  for ( let i = 0, dstOffset = 0; dstOffset !== nValues; ++ i ) {

    const srcOffset = order[ i ]! * stride;

    for ( let j = 0; j !== stride; ++ j ) {

      result[ dstOffset ++ ] = values[ srcOffset + j ]!;

    }

  }

  return result;

}

function flattenJSON( jsonKeys: Array<number> | KeyframeJSONLike[], times: Array<number>, values: Array<number>, valuePropertyName: string ): void {

  const keys = jsonKeys as KeyframeJSONLike[];
  let i = 1, key = keys[ 0 ];

  while ( key !== undefined && key[ valuePropertyName ] === undefined ) {

    key = keys[ i ++ ];

  }

  if ( key === undefined ) return; // no data

  let value = key[ valuePropertyName ];
  if ( value === undefined ) return; // no data

  if ( Array.isArray( value ) ) {

    do {

      value = key![ valuePropertyName ];

      if ( value !== undefined ) {

        times.push( key!.time );
        values.push( ...value ); // push all elements

      }

      key = keys[ i ++ ];

    } while ( key !== undefined );

  } else if ( value.toArray !== undefined ) {

    // ...assume THREE.Math-ish

    do {

      value = key![ valuePropertyName ];

      if ( value !== undefined ) {

        times.push( key!.time );
        value.toArray( values, values.length );

      }

      key = keys[ i ++ ];

    } while ( key !== undefined );

  } else {

    // otherwise push as-is

    do {

      value = key![ valuePropertyName ];

      if ( value !== undefined ) {

        times.push( key!.time );
        values.push( value );

      }

      key = keys[ i ++ ];

    } while ( key !== undefined );

  }

}

function subclip( sourceClip: AnimationClip, name: string, startFrame: number, endFrame: number, fps = 30 ): AnimationClip {

  const clip = sourceClip.clone();

  clip.name = name;

  const tracks: AnimationClip['tracks'] = [];

  for ( let i = 0; i < clip.tracks.length; ++ i ) {

    const track = clip.tracks[ i ]!;
    const valueSize = track.getValueSize();

    const times: number[] = [];
    const values: number[] = [];

    for ( let j = 0; j < track.times.length; ++ j ) {

      const frame = track.times[ j ]! * fps;

      if ( frame < startFrame || frame >= endFrame ) continue;

      times.push( track.times[ j ]! );

      for ( let k = 0; k < valueSize; ++ k ) {

        values.push( track.values[ j * valueSize + k ]! );

      }

    }

    if ( times.length === 0 ) continue;

    track.times = convertArray( times, track.times.constructor as TypedArrayConstructor ) as Float32Array;
    track.values = convertArray( values, track.values.constructor as TypedArrayConstructor ) as Float32Array;

    tracks.push( track );

  }

  clip.tracks = tracks;

  // find minimum .times value across all tracks in the trimmed clip

  let minStartTime = Infinity;

  for ( let i = 0; i < clip.tracks.length; ++ i ) {

    if ( minStartTime > clip.tracks[ i ]!.times[ 0 ]! ) {

      minStartTime = clip.tracks[ i ]!.times[ 0 ]!;

    }

  }

  // shift all tracks such that clip begins at t=0

  for ( let i = 0; i < clip.tracks.length; ++ i ) {

    clip.tracks[ i ]!.shift( - 1 * minStartTime );

  }

  clip.resetDuration();

  return clip;

}

function makeClipAdditive( targetClip: AnimationClip, referenceFrame = 0, referenceClip = targetClip, fps = 30 ): AnimationClip {

  if ( fps <= 0 ) fps = 30;

  const numTracks = referenceClip.tracks.length;
  const referenceTime = referenceFrame / fps;

  // Make each track's values relative to the values at the reference frame
  for ( let i = 0; i < numTracks; ++ i ) {

    const referenceTrack = referenceClip.tracks[ i ]!;
    const referenceTrackType = referenceTrack.ValueTypeName;

    // Skip this track if it's non-numeric
    if ( referenceTrackType === 'bool' || referenceTrackType === 'string' ) continue;

    // Find the track in the target clip whose name and type matches the reference track
    const targetTrack = targetClip.tracks.find( function ( track ) {

      return track.name === referenceTrack.name
        && track.ValueTypeName === referenceTrackType;

    } );

    if ( targetTrack === undefined ) continue;

    let referenceOffset = 0;
    const referenceValueSize = referenceTrack.getValueSize();

    if ( referenceTrack.createInterpolant!.isInterpolantFactoryMethodGLTFCubicSpline ) {

      referenceOffset = referenceValueSize / 3;

    }

    let targetOffset = 0;
    const targetValueSize = targetTrack.getValueSize();

    if ( targetTrack.createInterpolant!.isInterpolantFactoryMethodGLTFCubicSpline ) {

      targetOffset = targetValueSize / 3;

    }

    const lastIndex = referenceTrack.times.length - 1;
    let referenceValue: TypedArray;

    // Find the value to subtract out of the track
    if ( referenceTime <= referenceTrack.times[ 0 ]! ) {

      // Reference frame is earlier than the first keyframe, so just use the first keyframe
      const startIndex = referenceOffset;
      const endIndex = referenceValueSize - referenceOffset;
      referenceValue = referenceTrack.values.slice( startIndex, endIndex );

    } else if ( referenceTime >= referenceTrack.times[ lastIndex ]! ) {

      // Reference frame is after the last keyframe, so just use the last keyframe
      const startIndex = lastIndex * referenceValueSize + referenceOffset;
      const endIndex = startIndex + referenceValueSize - referenceOffset;
      referenceValue = referenceTrack.values.slice( startIndex, endIndex );

    } else {

      // Interpolate to the reference value
      const interpolant = referenceTrack.createInterpolant!();
      interpolant.evaluate( referenceTime );
      referenceValue = interpolant.resultBuffer.slice();

    }

    // Conjugate the quaternion
    if ( referenceTrackType === 'quaternion' ) {

      const referenceQuat = new Quaternion().fromArray( referenceValue ).normalize().conjugate();
      referenceQuat.toArray( referenceValue );

    }

    // Subtract the reference value from all of the track values

    const numTimes = targetTrack.times.length;
    for ( let j = 0; j < numTimes; ++ j ) {

      const valueStart = j * targetValueSize + targetOffset;

      if ( referenceTrackType === 'quaternion' ) {

        // Multiply the conjugate for quaternion track types
        Quaternion.multiplyQuaternionsFlat(
          targetTrack.values,
          valueStart,
          referenceValue,
          0,
          targetTrack.values,
          valueStart
        );

      } else {

        const valueEnd = targetValueSize - targetOffset * 2;

        // Subtract each value for all other numeric track types
        for ( let k = 0; k < valueEnd; ++ k ) {

          targetTrack.values[ valueStart + k ]! -= referenceValue[ k ]!;

        }

      }

    }

  }

  targetClip.blendMode = AdditiveAnimationBlendMode;

  return targetClip;

}

export class AnimationUtils {

  static convertArray( array: TypedArray | number[], type: TypedArrayConstructor | ArrayConstructor ): TypedArray | number[] {

    return convertArray( array, type );

  }

  static isTypedArray( object: unknown ): boolean {

    return isTypedArray( object );

  }

  static hasTangents( settings?: Partial<KeyframeTrackSettings> | null ): boolean {

    return hasTangents( settings );

  }

  static getKeyframeOrder( times: Array<number> ): Array<number> {

    return getKeyframeOrder( times );

  }

  static sortedArray( values: Array<number>, stride: number, order: Array<number> ): Array<number> {

    return sortedArray( values, stride, order );

  }

  static flattenJSON( jsonKeys: Array<number> | KeyframeJSONLike[], times: Array<number>, values: Array<number>, valuePropertyName: string ): void {

    flattenJSON( jsonKeys, times, values, valuePropertyName );

  }

  static subclip( sourceClip: AnimationClip, name: string, startFrame: number, endFrame: number, fps = 30 ): AnimationClip {

    return subclip( sourceClip, name, startFrame, endFrame, fps );

  }

  static makeClipAdditive( targetClip: AnimationClip, referenceFrame?: number, referenceClip?: AnimationClip, fps?: number ): AnimationClip {

    return makeClipAdditive( targetClip, referenceFrame, referenceClip, fps );

  }

}

export {
  convertArray,
  isTypedArray,
  hasTangents,
  getKeyframeOrder,
  sortedArray,
  flattenJSON,
  subclip,
  makeClipAdditive
};
