// The global native audio context used by AudioLoader and the audio classes; behaviour-identical to three.js AudioContext.
// Translated from three.js r187 src/audio/AudioContext.js

import type { AudioContextConstructorLike, AudioContextLike } from '../loaders/LoaderInterfaces.ts';

let _context: AudioContextLike | undefined;

interface AudioScope {
  AudioContext?: AudioContextConstructorLike;
  webkitAudioContext?: AudioContextConstructorLike;
}

export class AudioContext {

  /** Returns the global native audio context (created on first use from `window.AudioContext`). */
  static getContext(): AudioContextLike {

    if ( _context === undefined ) {

      // Written so the emitted code reads `new (window.AudioContext || window.webkitAudioContext)()` like three's, error message included.
      _context = new ( ( window as unknown as AudioScope ).AudioContext || ( window as unknown as AudioScope ).webkitAudioContext as AudioContextConstructorLike )();

    }

    return _context;

  }

  /** Allows to set the global native audio context from outside. */
  static setContext( value: AudioContextLike ): void {

    _context = value;

  }

}
