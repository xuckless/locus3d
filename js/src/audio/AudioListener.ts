// The virtual listener of all positional and non-positional audio in a scene (master gain, optional filter, listener pose); behaviour-identical to three.js AudioListener.
// Translated from three.js r187 src/audio/AudioListener.js
// Locus-only: the param updates run in updateMatrixWorld as in three, and for deferred renders (which never call it on main) by
// its ordered 'after' update hook (core/update-hooks.ts).

import { Timer } from '../core/Timer.ts';
import { Object3D } from '../core/Object3D.ts';
import { AudioContext } from './AudioContext.ts';
import { registerUpdateHook } from '../core/update-hooks.ts';
import { Quaternion } from '../math/Quaternion.ts';
import { Vector3 } from '../math/Vector3.ts';
import type { SpatialAudioListenerLike } from './AudioInterfaces.ts';

const _position = /*@__PURE__*/ new Vector3();
const _quaternion = /*@__PURE__*/ new Quaternion();
const _scale = /*@__PURE__*/ new Vector3();

const _forward = /*@__PURE__*/ new Vector3();
const _up = /*@__PURE__*/ new Vector3();

/** The body three runs in AudioListener.updateMatrixWorld after the base update. */
const updateListenerParams = ( listenerObject: SpatialAudioListenerLike ): void => {

  listenerObject._timer.update();

  const listener = listenerObject.context.listener;

  listenerObject.timeDelta = listenerObject._timer.getDelta();

  listenerObject.matrixWorld.decompose( _position, _quaternion, _scale );

  // the initial forward and up directions must be orthogonal
  _forward.set( 0, 0, - 1 ).applyQuaternion( _quaternion );
  _up.set( 0, 1, 0 ).applyQuaternion( _quaternion );

  if ( listener.positionX ) {

    // code path for Chrome (see #14393)

    const endTime = listenerObject.context.currentTime + listenerObject.timeDelta;

    listener.positionX.linearRampToValueAtTime( _position.x, endTime );
    listener.positionY.linearRampToValueAtTime( _position.y, endTime );
    listener.positionZ.linearRampToValueAtTime( _position.z, endTime );
    listener.forwardX.linearRampToValueAtTime( _forward.x, endTime );
    listener.forwardY.linearRampToValueAtTime( _forward.y, endTime );
    listener.forwardZ.linearRampToValueAtTime( _forward.z, endTime );
    listener.upX.linearRampToValueAtTime( _up.x, endTime );
    listener.upY.linearRampToValueAtTime( _up.y, endTime );
    listener.upZ.linearRampToValueAtTime( _up.z, endTime );

  } else {

    listener.setPosition( _position.x, _position.y, _position.z );
    listener.setOrientation( _forward.x, _forward.y, _forward.z, _up.x, _up.y, _up.z );

  }

};

/**
 * The class represents a virtual listener of the all positional and non-positional audio effects
 * in the scene. A three.js application usually creates a single listener. It is a mandatory
 * constructor parameter for audios entities like Audio and PositionalAudio.
 *
 * In most cases, the listener object is a child of the camera. So the 3D transformation of the
 * camera represents the 3D transformation of the listener.
 */
class AudioListener extends Object3D {

  declare readonly context: globalThis.AudioContext;
  declare readonly gain: GainNode;
  declare readonly filter: AudioNode | null;
  declare readonly timeDelta: number;
  declare _timer: Timer;

  /** Constructs a new audio listener. */
  constructor() {

    super();

    registerUpdateHook( this, 'after', updateListenerParams as ( o: AudioListener ) => void, true );

    this.type = 'AudioListener';

    /** The native audio context. */
    this.context = AudioContext.getContext() as unknown as globalThis.AudioContext;

    /** The gain node used for volume control. */
    this.gain = this.context.createGain();
    this.gain.connect( this.context.destination );

    /** An optional filter, defined via `setFilter`. */
    this.filter = null;

    /** Time delta values required for `linearRampToValueAtTime()` usage. */
    this.timeDelta = 0;

    // private

    this._timer = new Timer();

  }

  /**
   * Returns the listener's input node.
   *
   * This method is used by other audio nodes to connect to this listener.
   */
  getInput(): GainNode {

    return this.gain;

  }

  /** Removes the current filter from this listener. */
  removeFilter(): this {

    if ( this.filter !== null ) {

      this.gain.disconnect( this.filter );
      this.filter.disconnect( this.context.destination );
      this.gain.connect( this.context.destination );
      ( this as { filter: AudioNode | null } ).filter = null;

    }

    return this;

  }

  /** Returns the current set filter. */
  getFilter(): AudioNode | null {

    return this.filter;

  }

  /** Sets the given filter to this listener. */
  setFilter( value: AudioNode ): this {

    if ( this.filter !== null ) {

      this.gain.disconnect( this.filter );
      this.filter.disconnect( this.context.destination );

    } else {

      this.gain.disconnect( this.context.destination );

    }

    ( this as { filter: AudioNode | null } ).filter = value;
    this.gain.connect( this.filter! );
    this.filter!.connect( this.context.destination );

    return this;

  }

  /** Returns the applications master volume. */
  getMasterVolume(): number {

    return this.gain.gain.value;

  }

  /** Sets the applications master volume. This volume setting affects all audio nodes in the scene. */
  setMasterVolume( value: number ): this {

    this.gain.gain.setTargetAtTime( value, this.context.currentTime, 0.01 );

    return this;

  }

  override updateMatrixWorld( force?: boolean ): void {

    super.updateMatrixWorld( force );

    updateListenerParams( this );

  }

}

export { AudioListener };
