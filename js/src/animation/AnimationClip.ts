// A named set of keyframe tracks with a duration and blend mode, plus JSON and morph-target factories; behaviour-identical to three.js AnimationClip.
// Translated from three.js r187 src/animation/AnimationClip.js

import * as AnimationUtils from './AnimationUtils.ts';
import { KeyframeTrack } from './KeyframeTrack.ts';
import { BooleanKeyframeTrack } from './tracks/BooleanKeyframeTrack.ts';
import { ColorKeyframeTrack } from './tracks/ColorKeyframeTrack.ts';
import { NumberKeyframeTrack } from './tracks/NumberKeyframeTrack.ts';
import { QuaternionKeyframeTrack } from './tracks/QuaternionKeyframeTrack.ts';
import { StringKeyframeTrack } from './tracks/StringKeyframeTrack.ts';
import { VectorKeyframeTrack } from './tracks/VectorKeyframeTrack.ts';
import { generateUUID } from '../math/MathUtils.ts';
import { NormalAnimationBlendMode } from '../constants.ts';
import type { KeyframeTrackJSON } from './KeyframeTrack.ts';
import type { KeyframeJSONLike } from './AnimationInterfaces.ts';
import type { AnimationBlendMode, AnimationClipHolderLike, MorphTarget, MorphTargetNamedLike } from './AnimationInterfaces.ts';

export interface AnimationClipJSON {
  name: string;
  duration: number;
  tracks: KeyframeTrackJSON[];
  uuid: string;
  blendMode: AnimationBlendMode;
  /** JSON-encoded `userData` (written by toJSON, read by parse). */
  userData?: string;
  /** Frames per second of the track times (read by parse; absent in toJSON output). */
  fps?: number;
}

export class AnimationClip {

  declare name: string;
  declare tracks: Array<KeyframeTrack>;
  declare duration: number;
  declare blendMode: AnimationBlendMode;
  declare readonly uuid: string;
  declare userData: Record<string, unknown>;

  constructor( name = '', duration = - 1, tracks: Array<KeyframeTrack> = [], blendMode: AnimationBlendMode = NormalAnimationBlendMode ) {

    this.name = name;

    this.tracks = tracks;

    this.duration = duration;

    this.blendMode = blendMode;

    this.uuid = generateUUID();

    this.userData = {};

    // this means it should figure out its duration by scanning the tracks
    if ( this.duration < 0 ) {

      this.resetDuration();

    }

  }

  static parse( json: AnimationClipJSON ): AnimationClip {

    const tracks: KeyframeTrack[] = [],
      jsonTracks = json.tracks,
      frameTime = 1.0 / ( json.fps || 1.0 );

    for ( let i = 0, n = jsonTracks.length; i !== n; ++ i ) {

      tracks.push( parseKeyframeTrack( jsonTracks[ i ]! ).scale( frameTime ) );

    }

    const clip = new this( json.name, json.duration, tracks, json.blendMode );
    ( clip as { uuid: string } ).uuid = json.uuid;

    clip.userData = JSON.parse( json.userData || '{}' );

    return clip;

  }

  static toJSON( clip: AnimationClip ): AnimationClipJSON {

    const tracks: KeyframeTrackJSON[] = [],
      clipTracks = clip.tracks;

    const json = {

      'name': clip.name,
      'duration': clip.duration,
      'tracks': tracks,
      'uuid': clip.uuid,
      'blendMode': clip.blendMode,
      'userData': JSON.stringify( clip.userData ),

    };

    for ( let i = 0, n = clipTracks.length; i !== n; ++ i ) {

      tracks.push( KeyframeTrack.toJSON( clipTracks[ i ]! ) );

    }

    return json;

  }

  static CreateFromMorphTargetSequence( name: string, morphTargetSequence: Array<MorphTargetNamedLike>, fps: number, noLoop: boolean ): AnimationClip {

    const numMorphTargets = morphTargetSequence.length;
    const tracks: KeyframeTrack[] = [];

    for ( let i = 0; i < numMorphTargets; i ++ ) {

      let times: number[] = [];
      let values: number[] = [];

      times.push(
        ( i + numMorphTargets - 1 ) % numMorphTargets,
        i,
        ( i + 1 ) % numMorphTargets );

      values.push( 0, 1, 0 );

      const order = AnimationUtils.getKeyframeOrder( times );
      times = AnimationUtils.sortedArray( times, 1, order );
      values = AnimationUtils.sortedArray( values, 1, order );

      // if there is a key at the first frame, duplicate it as the
      // last frame as well for perfect loop.
      if ( ! noLoop && times[ 0 ] === 0 ) {

        times.push( numMorphTargets );
        values.push( values[ 0 ]! );

      }

      tracks.push(
        new NumberKeyframeTrack(
          '.morphTargetInfluences[' + morphTargetSequence[ i ]!.name + ']',
          times, values
        ).scale( 1.0 / fps ) );

    }

    return new this( name, - 1, tracks );

  }

  static findByName( objectOrClipArray: Array<AnimationClip> | AnimationClipHolderLike, name: string ): AnimationClip | null {

    let clipArray = objectOrClipArray as Array<AnimationClip>;

    if ( ! Array.isArray( objectOrClipArray ) ) {

      const o = objectOrClipArray as AnimationClipHolderLike;
      clipArray = o.geometry && o.geometry.animations || o.animations;

    }

    for ( let i = 0; i < clipArray.length; i ++ ) {

      if ( clipArray[ i ]!.name === name ) {

        return clipArray[ i ]!;

      }

    }

    return null;

  }

  static CreateClipsFromMorphTargetSequences( morphTargets: Array<MorphTargetNamedLike>, fps: number, noLoop: boolean ): Array<AnimationClip> {

    const animationToMorphTargets: Record<string, MorphTargetNamedLike[]> = {};

    // tested with https://regex101.com/ on trick sequences
    // such flamingo_flyA_003, flamingo_run1_003, crdeath0059
    const pattern = /^([\w-]*?)([\d]+)$/;

    // sort morph target names into animation groups based
    // patterns like Walk_001, Walk_002, Run_001, Run_002
    for ( let i = 0, il = morphTargets.length; i < il; i ++ ) {

      const morphTarget = morphTargets[ i ]!;
      const parts = morphTarget.name.match( pattern );

      if ( parts && parts.length > 1 ) {

        const name = parts[ 1 ]!;

        let animationMorphTargets = animationToMorphTargets[ name ];

        if ( ! animationMorphTargets ) {

          animationToMorphTargets[ name ] = animationMorphTargets = [];

        }

        animationMorphTargets.push( morphTarget );

      }

    }

    const clips: AnimationClip[] = [];

    for ( const name in animationToMorphTargets ) {

      clips.push( this.CreateFromMorphTargetSequence( name, animationToMorphTargets[ name ]!, fps, noLoop ) );

    }

    return clips;

  }

  resetDuration(): AnimationClip {

    const tracks = this.tracks;
    let duration = 0;

    for ( let i = 0, n = tracks.length; i !== n; ++ i ) {

      const track = this.tracks[ i ]!;

      duration = Math.max( duration, track.times[ track.times.length - 1 ]! );

    }

    this.duration = duration;

    return this;

  }

  trim(): AnimationClip {

    for ( let i = 0; i < this.tracks.length; i ++ ) {

      this.tracks[ i ]!.trim( 0, this.duration );

    }

    return this;

  }

  validate(): boolean {

    let valid = true;

    for ( let i = 0; i < this.tracks.length; i ++ ) {

      valid = valid && this.tracks[ i ]!.validate();

    }

    return valid;

  }

  optimize(): AnimationClip {

    for ( let i = 0; i < this.tracks.length; i ++ ) {

      this.tracks[ i ]!.optimize();

    }

    return this;

  }

  clone(): this {

    const tracks: KeyframeTrack[] = [];

    for ( let i = 0; i < this.tracks.length; i ++ ) {

      tracks.push( this.tracks[ i ]!.clone() );

    }

    const clip = new ( this.constructor as new ( name: string, duration: number, tracks: KeyframeTrack[], blendMode: AnimationBlendMode ) => this )( this.name, this.duration, tracks, this.blendMode );

    clip.userData = JSON.parse( JSON.stringify( this.userData ) );

    return clip;

  }

  toJSON(): AnimationClipJSON {

    return ( this.constructor as typeof AnimationClip ).toJSON( this );

  }

}

function getTrackTypeForValueTypeName( typeName: string ): typeof KeyframeTrack {

  switch ( typeName.toLowerCase() ) {

    case 'scalar':
    case 'double':
    case 'float':
    case 'number':
    case 'integer':

      return NumberKeyframeTrack as typeof KeyframeTrack;

    case 'vector':
    case 'vector2':
    case 'vector3':
    case 'vector4':

      return VectorKeyframeTrack as typeof KeyframeTrack;

    case 'color':

      return ColorKeyframeTrack as typeof KeyframeTrack;

    case 'quaternion':

      return QuaternionKeyframeTrack as typeof KeyframeTrack;

    case 'bool':
    case 'boolean':

      return BooleanKeyframeTrack as typeof KeyframeTrack;

    case 'string':

      return StringKeyframeTrack as typeof KeyframeTrack;

  }

  throw new Error( 'THREE.KeyframeTrack: Unsupported typeName: ' + typeName );

}

function parseKeyframeTrack( json: KeyframeTrackJSON & { keys?: KeyframeJSONLike[] } ): KeyframeTrack {

  if ( json.type === undefined ) {

    throw new Error( 'THREE.KeyframeTrack: track type undefined, can not parse' );

  }

  const trackType = getTrackTypeForValueTypeName( json.type );

  if ( json.times === undefined ) {

    const times: number[] = [], values: number[] = [];

    AnimationUtils.flattenJSON( json.keys!, times, values, 'value' );

    json.times = times;
    json.values = values;

  }

  let track: KeyframeTrack;

  // derived classes can define a static parse method
  const parse = ( trackType as unknown as { parse?: ( json: KeyframeTrackJSON ) => KeyframeTrack } ).parse;
  if ( parse !== undefined ) {

    track = parse( json );

  } else {

    // by default, we assume a constructor compatible with the base
    track = new trackType( json.name, json.times, json.values, json.interpolation );

  }

  if ( AnimationUtils.hasTangents( json.settings ) ) {

    track.settings = {
      inTangents: AnimationUtils.convertArray( json.settings!.inTangents, Float32Array ),
      outTangents: AnimationUtils.convertArray( json.settings!.outTangents, Float32Array )
    };

  }

  return track;

}
