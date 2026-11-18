// A non-positional audio source (buffer, media element, media stream or node; playback control, filters); behaviour-identical to three.js Audio.
// Translated from three.js r187 src/audio/Audio.js

import { Object3D } from '../core/Object3D.ts';
import { warn } from '../utils.ts';
import type { AudioListener } from './AudioListener.ts';

/** Represents a non-positional ( global ) audio object. */
class Audio<TNode extends AudioNode = GainNode> extends Object3D {

  declare readonly listener: AudioListener;
  declare readonly context: AudioContext;
  declare readonly gain: GainNode;
  declare autoplay: boolean;
  declare buffer: AudioBuffer | null;
  declare detune: number;
  declare loop: boolean;
  declare loopStart: number;
  declare loopEnd: number;
  declare offset: number;
  declare duration: number | undefined;
  declare playbackRate: number;
  declare isPlaying: boolean;
  declare hasPlaybackControl: boolean;
  declare source: AudioNode | null;
  declare sourceType: 'empty' | 'audioNode' | 'mediaNode' | 'mediaStreamNode' | 'buffer';
  declare _startedAt: number;
  declare _progress: number;
  declare _connected: boolean;
  declare filters: AudioNode[];

  /**
   * Constructs a new audio.
   *
   * @param listener - The global audio listener.
   */
  constructor( listener: AudioListener ) {

    super();

    this.type = 'Audio';

    /** The global audio listener. */
    this.listener = listener;

    /** The audio context. */
    this.context = listener.context;

    /** The gain node used for volume control. */
    this.gain = this.context.createGain();
    this.gain.connect( listener.getInput() );

    /** Whether to start playback automatically or not. */
    this.autoplay = false;

    /** A reference to an audio buffer. Defined via `setBuffer`. */
    this.buffer = null;

    /** Modify pitch, measured in cents. +/- 100 is a semitone. +/- 1200 is an octave. */
    this.detune = 0;

    /** Whether the audio should loop or not. */
    this.loop = false;

    /** Defines where in the audio buffer the replay should start, in seconds. */
    this.loopStart = 0;

    /** Defines where in the audio buffer the replay should stop, in seconds. */
    this.loopEnd = 0;

    /** An offset to the time within the audio buffer the playback should begin, in seconds. */
    this.offset = 0;

    /** Overrides the default duration of the audio. */
    this.duration = undefined;

    /** The playback speed. */
    this.playbackRate = 1;

    /** Indicates whether the audio is playing or not. */
    this.isPlaying = false;

    /** Indicates whether the audio playback can be controlled with `play`, `pause` etc. */
    this.hasPlaybackControl = true;

    /** Holds a reference to the current audio source. */
    this.source = null;

    /** Defines the source type. */
    this.sourceType = 'empty';

    this._startedAt = 0;
    this._progress = 0;
    this._connected = false;

    /** Can be used to apply a variety of low-order filters to create more complex sound effects. */
    this.filters = [];

  }

  /** Returns the output audio node. */
  getOutput(): TNode {

    return this.gain as unknown as TNode;

  }

  /** Sets the given audio node as the source of this instance. */
  setNodeSource( audioNode: AudioNode ): this {

    this.hasPlaybackControl = false;
    this.sourceType = 'audioNode';
    this.source = audioNode;
    this.connect();

    return this;

  }

  /** Sets the given media element as the source of this instance. */
  setMediaElementSource( mediaElement: HTMLMediaElement ): this {

    this.hasPlaybackControl = false;
    this.sourceType = 'mediaNode';
    this.source = this.context.createMediaElementSource( mediaElement );
    this.connect();

    return this;

  }

  /** Sets the given media stream as the source of this instance. */
  setMediaStreamSource( mediaStream: MediaStream ): this {

    this.hasPlaybackControl = false;
    this.sourceType = 'mediaStreamNode';
    this.source = this.context.createMediaStreamSource( mediaStream );
    this.connect();

    return this;

  }

  /** Sets the given audio buffer as the source of this instance. */
  setBuffer( audioBuffer: AudioBuffer ): this {

    this.buffer = audioBuffer;
    this.sourceType = 'buffer';

    if ( this.autoplay ) this.play();

    return this;

  }

  /** Starts the playback of the audio. Can only be used with compatible audio sources that allow playback control. */
  play( delay = 0 ): this | undefined {

    if ( this.isPlaying === true ) {

      warn( 'Audio: Audio is already playing.' );
      return;

    }

    if ( this.hasPlaybackControl === false ) {

      warn( 'Audio: this Audio has no playback control.' );
      return;

    }

    this._startedAt = this.context.currentTime + delay;

    const source = this.context.createBufferSource();
    source.buffer = this.buffer;
    source.loop = this.loop;
    source.loopStart = this.loopStart;
    source.loopEnd = this.loopEnd;
    source.onended = this.onEnded.bind( this );
    source.start( this._startedAt, this._progress + this.offset, this.duration );

    this.isPlaying = true;

    this.source = source;

    this.setDetune( this.detune );
    this.setPlaybackRate( this.playbackRate );

    return this.connect();

  }

  /** Pauses the playback of the audio. */
  pause(): this | undefined {

    if ( this.hasPlaybackControl === false ) {

      warn( 'Audio: this Audio has no playback control.' );
      return;

    }

    if ( this.isPlaying === true ) {

      // update current progress

      this._progress += Math.max( this.context.currentTime - this._startedAt, 0 ) * this.playbackRate;

      if ( this.loop === true ) {

        // ensure _progress does not exceed duration with looped audios

        this._progress = this._progress % ( this.duration || this.buffer!.duration );

      }

      ( this.source as AudioBufferSourceNode ).stop();
      ( this.source as AudioBufferSourceNode ).onended = null;

      this.isPlaying = false;

    }

    return this;

  }

  /** Stops the playback of the audio. */
  stop( delay = 0 ): this | undefined {

    if ( this.hasPlaybackControl === false ) {

      warn( 'Audio: this Audio has no playback control.' );
      return;

    }

    this._progress = 0;

    if ( this.source !== null ) {

      ( this.source as AudioBufferSourceNode ).stop( this.context.currentTime + delay );
      ( this.source as AudioBufferSourceNode ).onended = null;

    }

    this.isPlaying = false;

    return this;

  }

  /** Connects to the audio source. This is used internally on initialisation and when setting / removing filters. */
  connect(): this {

    if ( this.filters.length > 0 ) {

      this.source!.connect( this.filters[ 0 ]! );

      for ( let i = 1, l = this.filters.length; i < l; i ++ ) {

        this.filters[ i - 1 ]!.connect( this.filters[ i ]! );

      }

      this.filters[ this.filters.length - 1 ]!.connect( this.getOutput() );

    } else {

      this.source!.connect( this.getOutput() );

    }

    this._connected = true;

    return this;

  }

  /** Disconnects to the audio source. This is used internally on initialisation and when setting / removing filters. */
  disconnect(): this | undefined {

    if ( this._connected === false ) {

      return;

    }

    if ( this.filters.length > 0 ) {

      this.source!.disconnect( this.filters[ 0 ]! );

      for ( let i = 1, l = this.filters.length; i < l; i ++ ) {

        this.filters[ i - 1 ]!.disconnect( this.filters[ i ]! );

      }

      this.filters[ this.filters.length - 1 ]!.disconnect( this.getOutput() );

    } else {

      this.source!.disconnect( this.getOutput() );

    }

    this._connected = false;

    return this;

  }

  /** Returns the current set filters. */
  getFilters(): AudioNode[] {

    return this.filters;

  }

  /** Sets an array of filters and connects them with the audio source. */
  setFilters( value?: AudioNode[] ): this {

    if ( ! value ) value = [];

    if ( this._connected === true ) {

      this.disconnect();
      this.filters = value.slice();
      this.connect();

    } else {

      this.filters = value.slice();

    }

    return this;

  }

  /** Defines the detune. */
  setDetune( value: number ): this {

    this.detune = value;

    if ( this.isPlaying === true && ( this.source as AudioBufferSourceNode ).detune !== undefined ) {

      ( this.source as AudioBufferSourceNode ).detune.setTargetAtTime( this.detune, this.context.currentTime, 0.01 );

    }

    return this;

  }

  /** Returns the detune. */
  getDetune(): number {

    return this.detune;

  }

  /** Returns the first filter in the list of filters. */
  getFilter(): AudioNode | undefined {

    return this.getFilters()[ 0 ];

  }

  /** Applies a single filter node to the audio. */
  setFilter( filter?: AudioNode ): this {

    return this.setFilters( filter ? [ filter ] : [] );

  }

  /** Sets the playback rate. Can only be used with compatible audio sources that allow playback control. */
  setPlaybackRate( value?: number ): this | undefined {

    if ( this.hasPlaybackControl === false ) {

      warn( 'Audio: this Audio has no playback control.' );
      return;

    }

    this.playbackRate = value as number;

    if ( this.isPlaying === true ) {

      ( this.source as AudioBufferSourceNode ).playbackRate.setTargetAtTime( this.playbackRate, this.context.currentTime, 0.01 );

    }

    return this;

  }

  /** Returns the current playback rate. */
  getPlaybackRate(): number {

    return this.playbackRate;

  }

  /** Automatically called when playback finished. */
  onEnded(): void {

    this.isPlaying = false;
    this._progress = 0;

  }

  /** Returns the loop flag. Can only be used with compatible audio sources that allow playback control. */
  getLoop(): boolean {

    if ( this.hasPlaybackControl === false ) {

      warn( 'Audio: this Audio has no playback control.' );
      return false;

    }

    return this.loop;

  }

  /** Sets the loop flag. Can only be used with compatible audio sources that allow playback control. */
  setLoop( value: boolean ): this | undefined {

    if ( this.hasPlaybackControl === false ) {

      warn( 'Audio: this Audio has no playback control.' );
      return;

    }

    this.loop = value;

    if ( this.isPlaying === true ) {

      ( this.source as AudioBufferSourceNode ).loop = this.loop;

    }

    return this;

  }

  /** Sets the loop start value which defines where in the audio buffer the replay should start, in seconds. */
  setLoopStart( value: number ): this {

    this.loopStart = value;

    return this;

  }

  /** Sets the loop end value which defines where in the audio buffer the replay should stop, in seconds. */
  setLoopEnd( value: number ): this {

    this.loopEnd = value;

    return this;

  }

  /** Returns the volume. */
  getVolume(): number {

    return this.gain.gain.value;

  }

  /** Sets the volume. */
  setVolume( value: number ): this {

    this.gain.gain.setTargetAtTime( value, this.context.currentTime, 0.01 );

    return this;

  }

  override copy( source: Audio<any>, recursive?: boolean ): this {

    super.copy( source, recursive );

    if ( source.sourceType !== 'buffer' ) {

      warn( 'Audio: Audio source type cannot be copied.' );

      return this;

    }

    this.autoplay = source.autoplay;

    this.buffer = source.buffer;
    this.detune = source.detune;
    this.loop = source.loop;
    this.loopStart = source.loopStart;
    this.loopEnd = source.loopEnd;
    this.offset = source.offset;
    this.duration = source.duration;
    this.playbackRate = source.playbackRate;
    this.hasPlaybackControl = source.hasPlaybackControl;
    this.sourceType = source.sourceType;

    this.filters = source.filters.slice();

    return this;

  }

  override clone( recursive?: boolean ): this {

    return new ( this.constructor as new ( listener: AudioListener ) => this )( this.listener ).copy( this, recursive );

  }

}

export { Audio };
