// Base class of animation tracks: named time/value arrays plus interpolation selection; behaviour-identical to three.js KeyframeTrack.
// Translated from three.js r187 src/animation/KeyframeTrack.js

import {
  InterpolateLinear,
  InterpolateSmooth,
  InterpolateDiscrete,
  InterpolateBezier
} from '../constants.ts';
import { CubicInterpolant } from '../math/interpolants/CubicInterpolant.ts';
import { LinearInterpolant } from '../math/interpolants/LinearInterpolant.ts';
import { DiscreteInterpolant } from '../math/interpolants/DiscreteInterpolant.ts';
import { BezierInterpolant } from '../math/interpolants/BezierInterpolant.ts';
import * as AnimationUtils from './AnimationUtils.ts';
import { warn, error } from '../utils.ts';
import type { Interpolant } from '../math/Interpolant.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import type { InterpolationModes, TypedArrayConstructor } from './AnimationInterfaces.ts';

export interface KeyframeTrackSettings {
  inTangents: TypedArray | number[];
  outTangents: TypedArray | number[];
}

export interface KeyframeTrackJSON {
  name: string;
  times: number[];
  values: number[];
  interpolation?: InterpolationModes;
  type: string;
  settings?: {
    inTangents: number[];
    outTangents: number[];
  };
}

/** The interpolant factory stored in `createInterpolant`; loaders flag cubic-spline variants on the function itself. */
export type InterpolantFactoryMethod = ( ( result?: TypedArray ) => Interpolant<any> ) & { isInterpolantFactoryMethodGLTFCubicSpline?: boolean };

export class KeyframeTrack {

  declare name: string;
  declare times: Float32Array;
  declare values: Float32Array;
  declare settings?: KeyframeTrackSettings;
  // Always set by setInterpolation (the constructor calls it); optional only because @types/three omits it (keeps both type directions assignable).
  declare createInterpolant?: InterpolantFactoryMethod;
  declare ValueTypeName: string;
  declare TimeBufferType: TypedArrayConstructor | ArrayConstructor;
  declare ValueBufferType: TypedArrayConstructor | ArrayConstructor;
  declare DefaultInterpolation: InterpolationModes;

  constructor( name: string, times: ArrayLike<number>, values: ArrayLike<number | string | boolean>, interpolation?: InterpolationModes ) {

    if ( name === undefined ) throw new Error( 'THREE.KeyframeTrack: track name is undefined' );
    if ( times === undefined || times.length === 0 ) throw new Error( 'THREE.KeyframeTrack: no keyframes in track named ' + name );

    this.name = name;

    this.times = AnimationUtils.convertArray( times as number[], this.TimeBufferType ) as Float32Array;

    this.values = AnimationUtils.convertArray( values as number[], this.ValueBufferType ) as Float32Array;

    this.setInterpolation( interpolation || this.DefaultInterpolation );

  }

  static toJSON( track: KeyframeTrack ): KeyframeTrackJSON {

    const trackType = track.constructor as typeof KeyframeTrack;

    let json: KeyframeTrackJSON;

    // derived classes can define a static toJSON method
    if ( trackType.toJSON !== this.toJSON ) {

      json = trackType.toJSON( track );

    } else {

      // by default, we assume the data can be serialized as-is
      json = {

        'name': track.name,
        'times': AnimationUtils.convertArray( track.times, Array ) as number[],
        'values': AnimationUtils.convertArray( track.values, Array ) as number[]

      } as KeyframeTrackJSON;

      const interpolation = track.getInterpolation();

      if ( interpolation !== track.DefaultInterpolation ) {

        json.interpolation = interpolation;

      }

      if ( AnimationUtils.hasTangents( track.settings ) ) {

        json.settings = {
          inTangents: AnimationUtils.convertArray( track.settings!.inTangents, Array ) as number[],
          outTangents: AnimationUtils.convertArray( track.settings!.outTangents, Array ) as number[]
        };

      }

    }

    json.type = track.ValueTypeName; // mandatory

    return json;

  }

  InterpolantFactoryMethodDiscrete( result?: TypedArray ): DiscreteInterpolant {

    return new DiscreteInterpolant( this.times as TypedArray, this.values as TypedArray, this.getValueSize(), result );

  }

  InterpolantFactoryMethodLinear( result?: TypedArray ): LinearInterpolant {

    return new LinearInterpolant( this.times as TypedArray, this.values as TypedArray, this.getValueSize(), result );

  }

  InterpolantFactoryMethodSmooth( result?: TypedArray ): CubicInterpolant {

    return new CubicInterpolant( this.times as TypedArray, this.values as TypedArray, this.getValueSize(), result );

  }

  InterpolantFactoryMethodBezier( result?: TypedArray ): BezierInterpolant {

    const interpolant = new BezierInterpolant( this.times as TypedArray, this.values as TypedArray, this.getValueSize(), result );

    if ( this.settings ) {

      interpolant.inTangents = this.settings.inTangents as TypedArray;
      interpolant.outTangents = this.settings.outTangents as TypedArray;

    }

    return interpolant;

  }

  setInterpolation( interpolation: InterpolationModes ): this {

    let factoryMethod: InterpolantFactoryMethod | undefined;

    switch ( interpolation ) {

      case InterpolateDiscrete:

        factoryMethod = this.InterpolantFactoryMethodDiscrete as InterpolantFactoryMethod;

        break;

      case InterpolateLinear:

        factoryMethod = this.InterpolantFactoryMethodLinear as InterpolantFactoryMethod;

        break;

      case InterpolateSmooth:

        factoryMethod = this.InterpolantFactoryMethodSmooth as InterpolantFactoryMethod;

        break;

      case InterpolateBezier:

        factoryMethod = this.InterpolantFactoryMethodBezier as InterpolantFactoryMethod;

        break;

    }

    if ( factoryMethod === undefined ) {

      const message = 'unsupported interpolation for ' +
        this.ValueTypeName + ' keyframe track named ' + this.name;

      if ( this.createInterpolant === undefined ) {

        // fall back to default, unless the default itself is messed up
        if ( interpolation !== this.DefaultInterpolation ) {

          this.setInterpolation( this.DefaultInterpolation );

        } else {

          throw new Error( message ); // fatal, in this case

        }

      }

      warn( 'KeyframeTrack:', message );
      return this;

    }

    this.createInterpolant = factoryMethod;

    return this;

  }

  getInterpolation(): InterpolationModes {

    switch ( this.createInterpolant ) {

      case this.InterpolantFactoryMethodDiscrete:

        return InterpolateDiscrete;

      case this.InterpolantFactoryMethodLinear:

        return InterpolateLinear;

      case this.InterpolantFactoryMethodSmooth:

        return InterpolateSmooth;

      case this.InterpolantFactoryMethodBezier:

        return InterpolateBezier;

    }

    return undefined as never; // three returns undefined for a custom createInterpolant

  }

  getValueSize(): number {

    return this.values.length / this.times.length;

  }

  shift( timeOffset: number ): this {

    if ( timeOffset !== 0.0 ) {

      const times = this.times;

      for ( let i = 0, n = times.length; i !== n; ++ i ) {

        times[ i ]! += timeOffset;

      }

      if ( AnimationUtils.hasTangents( this.settings ) ) {

        shiftTangentTimes( this.settings!.inTangents, timeOffset );
        shiftTangentTimes( this.settings!.outTangents, timeOffset );

      }

    }

    return this;

  }

  scale( timeScale: number ): this {

    if ( timeScale !== 1.0 ) {

      const times = this.times;

      for ( let i = 0, n = times.length; i !== n; ++ i ) {

        times[ i ]! *= timeScale;

      }

      if ( AnimationUtils.hasTangents( this.settings ) ) {

        scaleTangentTimes( this.settings!.inTangents, timeScale );
        scaleTangentTimes( this.settings!.outTangents, timeScale );

      }

    }

    return this;

  }

  trim( startTime: number, endTime: number ): this {

    const times = this.times,
      nKeys = times.length;

    let from = 0,
      to = nKeys - 1;

    while ( from !== nKeys && times[ from ]! < startTime ) {

      ++ from;

    }

    while ( to !== - 1 && times[ to ]! > endTime ) {

      -- to;

    }

    ++ to; // inclusive -> exclusive bound

    if ( from !== 0 || to !== nKeys ) {

      // empty tracks are forbidden, so keep at least one keyframe
      if ( from >= to ) {

        to = Math.max( to, 1 );
        from = to - 1;

      }

      const stride = this.getValueSize();
      this.times = times.slice( from, to );
      this.values = this.values.slice( from * stride, to * stride );

    }

    return this;

  }

  validate(): boolean {

    let valid = true;

    const valueSize = this.getValueSize();
    if ( valueSize - Math.floor( valueSize ) !== 0 ) {

      error( 'KeyframeTrack: Invalid value size in track.', this );
      valid = false;

    }

    const times = this.times,
      values = this.values,

      nKeys = times.length;

    if ( nKeys === 0 ) {

      error( 'KeyframeTrack: Track is empty.', this );
      valid = false;

    }

    let prevTime: number | null = null;

    for ( let i = 0; i !== nKeys; i ++ ) {

      const currTime = times[ i ]!;

      if ( typeof currTime === 'number' && isNaN( currTime ) ) {

        error( 'KeyframeTrack: Time is not a valid number.', this, i, currTime );
        valid = false;
        break;

      }

      if ( prevTime !== null && prevTime > currTime ) {

        error( 'KeyframeTrack: Out of order keys.', this, i, currTime, prevTime );
        valid = false;
        break;

      }

      prevTime = currTime;

    }

    if ( values !== undefined ) {

      if ( AnimationUtils.isTypedArray( values ) ) {

        for ( let i = 0, n = values.length; i !== n; ++ i ) {

          const value = values[ i ]!;

          if ( isNaN( value ) ) {

            error( 'KeyframeTrack: Value is not a valid number.', this, i, value );
            valid = false;
            break;

          }

        }

      }

    }

    return valid;

  }

  optimize(): this {

    // (0,0,0,0,1,1,1,0,0,0,0,0,0,0) --> (0,0,1,1,0,0)

    // times or values may be shared with other tracks, so overwriting is unsafe
    const times = this.times.slice(),
      values = this.values.slice(),
      stride = this.getValueSize(),

      smoothInterpolation = this.getInterpolation() === InterpolateSmooth,

      lastIndex = times.length - 1;

    let writeIndex = 1;

    for ( let i = 1; i < lastIndex; ++ i ) {

      let keep = false;

      const time = times[ i ]!;
      const timeNext = times[ i + 1 ]!;

      // remove adjacent keyframes scheduled at the same time

      if ( time !== timeNext && ( i !== 1 || time !== times[ 0 ] ) ) {

        if ( ! smoothInterpolation ) {

          // remove unnecessary keyframes same as their neighbors

          const offset = i * stride,
            offsetP = offset - stride,
            offsetN = offset + stride;

          for ( let j = 0; j !== stride; ++ j ) {

            const value = values[ offset + j ]!;

            if ( value !== values[ offsetP + j ] ||
              value !== values[ offsetN + j ] ) {

              keep = true;
              break;

            }

          }

        } else {

          keep = true;

        }

      }

      // in-place compaction

      if ( keep ) {

        if ( i !== writeIndex ) {

          times[ writeIndex ] = times[ i ]!;

          const readOffset = i * stride,
            writeOffset = writeIndex * stride;

          for ( let j = 0; j !== stride; ++ j ) {

            values[ writeOffset + j ] = values[ readOffset + j ]!;

          }

        }

        ++ writeIndex;

      }

    }

    // flush last keyframe (compaction looks ahead)

    if ( lastIndex > 0 ) {

      times[ writeIndex ] = times[ lastIndex ]!;

      for ( let readOffset = lastIndex * stride, writeOffset = writeIndex * stride, j = 0; j !== stride; ++ j ) {

        values[ writeOffset + j ] = values[ readOffset + j ]!;

      }

      ++ writeIndex;

    }

    if ( writeIndex !== times.length ) {

      this.times = times.slice( 0, writeIndex );
      this.values = values.slice( 0, writeIndex * stride );

    } else {

      this.times = times;
      this.values = values;

    }

    return this;

  }

  clone(): this {

    const times = this.times.slice();
    const values = this.values.slice();

    const TypedKeyframeTrack = this.constructor as new ( name: string, times: ArrayLike<number>, values: ArrayLike<number> ) => this;
    const track = new TypedKeyframeTrack( this.name, times, values );

    // Interpolant argument to constructor is not saved, so copy the factory method directly.
    track.createInterpolant = this.createInterpolant;

    if ( AnimationUtils.hasTangents( this.settings ) ) {

      track.settings = {
        inTangents: this.settings!.inTangents.slice() as TypedArray | number[],
        outTangents: this.settings!.outTangents.slice() as TypedArray | number[]
      };

    }

    return track;

  }

}

function shiftTangentTimes( tangents: TypedArray | number[], timeOffset: number ): void {

  // tangents are [ time, value ] pairs, so only every second entry is a time

  for ( let i = 0, n = tangents.length; i !== n; i += 2 ) {

    tangents[ i ]! += timeOffset;

  }

}

function scaleTangentTimes( tangents: TypedArray | number[], timeScale: number ): void {

  // tangents are [ time, value ] pairs, so only every second entry is a time

  for ( let i = 0, n = tangents.length; i !== n; i += 2 ) {

    tangents[ i ]! *= timeScale;

  }

}

KeyframeTrack.prototype.ValueTypeName = '';

KeyframeTrack.prototype.TimeBufferType = Float32Array;

KeyframeTrack.prototype.ValueBufferType = Float32Array;

KeyframeTrack.prototype.DefaultInterpolation = InterpolateLinear;
