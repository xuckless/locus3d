// An audio source with a position in the scene (panner node, distance model, directional cone); behaviour-identical to three.js PositionalAudio.
// Translated from three.js r187 src/audio/PositionalAudio.js
// Locus-only: the panner param update runs in updateMatrixWorld as in three, and for deferred renders by
// its ordered 'after' update hook (core/update-hooks.ts), see AudioListener.ts.

import { Audio } from './Audio.ts';
import type { AudioListener } from './AudioListener.ts';
import { registerUpdateHook } from '../core/update-hooks.ts';
import { Quaternion } from '../math/Quaternion.ts';
import { Vector3 } from '../math/Vector3.ts';
import type { PositionalAudioParamsLike } from './AudioInterfaces.ts';

const _position = /*@__PURE__*/ new Vector3();
const _quaternion = /*@__PURE__*/ new Quaternion();
const _scale = /*@__PURE__*/ new Vector3();

const _orientation = /*@__PURE__*/ new Vector3();

/** The body three runs in PositionalAudio.updateMatrixWorld after the base update. */
const updatePannerParams = ( audio: PositionalAudioParamsLike ): void => {

  if ( audio.hasPlaybackControl === true && audio.isPlaying === false ) return;

  audio.matrixWorld.decompose( _position, _quaternion, _scale );

  _orientation.set( 0, 0, 1 ).applyQuaternion( _quaternion );

  const panner = audio.panner;

  if ( panner.positionX ) {

    // code path for Chrome and Firefox (see #14393)

    const endTime = audio.context.currentTime + audio.listener.timeDelta;

    panner.positionX.linearRampToValueAtTime( _position.x, endTime );
    panner.positionY.linearRampToValueAtTime( _position.y, endTime );
    panner.positionZ.linearRampToValueAtTime( _position.z, endTime );
    panner.orientationX.linearRampToValueAtTime( _orientation.x, endTime );
    panner.orientationY.linearRampToValueAtTime( _orientation.y, endTime );
    panner.orientationZ.linearRampToValueAtTime( _orientation.z, endTime );

  } else {

    panner.setPosition( _position.x, _position.y, _position.z );
    panner.setOrientation( _orientation.x, _orientation.y, _orientation.z );

  }

};

/** Represents a positional audio object. */
class PositionalAudio extends Audio<PannerNode> {

  declare readonly panner: PannerNode;

  /**
   * Constructs a positional audio.
   *
   * @param listener - The global audio listener.
   */
  constructor( listener: AudioListener ) {

    super( listener );

    registerUpdateHook( this, 'after', updatePannerParams as unknown as ( o: PositionalAudio ) => void, true );

    /** The panner node represents the location, direction, and behavior of an audio source in 3D space. */
    this.panner = this.context.createPanner();
    this.panner.panningModel = 'HRTF';
    this.panner.connect( this.gain );

  }

  override connect(): this {

    super.connect();

    this.panner.connect( this.gain );

    return this;

  }

  override disconnect(): this {

    super.disconnect();

    this.panner.disconnect( this.gain );

    return this;

  }

  override getOutput(): PannerNode {

    return this.panner;

  }

  /** Returns the current reference distance. */
  getRefDistance(): number {

    return this.panner.refDistance;

  }

  /**
   * Defines the reference distance for reducing volume as the audio source moves
   * further from the listener – i.e. the distance at which the volume reduction
   * starts taking effect.
   */
  setRefDistance( value: number ): this {

    this.panner.refDistance = value;

    return this;

  }

  /** Returns the current rolloff factor. */
  getRolloffFactor(): number {

    return this.panner.rolloffFactor;

  }

  /** Defines how quickly the volume is reduced as the source moves away from the listener. */
  setRolloffFactor( value: number ): this {

    this.panner.rolloffFactor = value;

    return this;

  }

  /** Returns the current distance model. */
  getDistanceModel(): 'linear' | 'inverse' | 'exponential' {

    return this.panner.distanceModel;

  }

  /** Defines which algorithm to use to reduce the volume of the audio source as it moves away from the listener. */
  setDistanceModel( value: 'linear' | 'inverse' | 'exponential' ): this {

    this.panner.distanceModel = value;

    return this;

  }

  /** Returns the current max distance. */
  getMaxDistance(): number {

    return this.panner.maxDistance;

  }

  /**
   * Defines the maximum distance between the audio source and the listener,
   * after which the volume is not reduced any further.
   *
   * This value is used only by the `linear` distance model.
   */
  setMaxDistance( value: number ): this {

    this.panner.maxDistance = value;

    return this;

  }

  /**
   * Sets the directional cone in which the audio can be listened.
   *
   * @param coneInnerAngle - An angle, in degrees, of a cone inside of which there will be no volume reduction.
   * @param coneOuterAngle - An angle, in degrees, of a cone outside of which the volume will be reduced by a constant value, defined by the `coneOuterGain` parameter.
   * @param coneOuterGain - The amount of volume reduction outside the cone defined by the `coneOuterAngle`. When set to `0`, no sound can be heard.
   */
  setDirectionalCone( coneInnerAngle: number, coneOuterAngle: number, coneOuterGain: number ): this {

    this.panner.coneInnerAngle = coneInnerAngle;
    this.panner.coneOuterAngle = coneOuterAngle;
    this.panner.coneOuterGain = coneOuterGain;

    return this;

  }

  override updateMatrixWorld( force?: boolean ): void {

    super.updateMatrixWorld( force );

    updatePannerParams( this );

  }

}

export { PositionalAudio };
