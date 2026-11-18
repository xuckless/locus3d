// Loads and decodes an audio file into an AudioBuffer through the global audio context; behaviour-identical to three.js AudioLoader.
// Translated from three.js r187 src/loaders/AudioLoader.js

import { AudioContext } from '../audio/AudioContext.ts';
import { FileLoader } from './FileLoader.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import { error } from '../utils.ts';

export class AudioLoader extends Loader<AudioBuffer> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  override load( url: string, onLoad: ( data: AudioBuffer ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): void {

    const scope = this;

    const loader = new FileLoader<ArrayBuffer>( this.manager );
    loader.setPriority( this.priority );
    loader.setCache( this.cache );
    loader.setResponseType( 'arraybuffer' );
    loader.setPath( this.path );
    loader.setRequestHeader( this.requestHeader );
    loader.setWithCredentials( this.withCredentials );
    loader.load( url, function ( buffer ) {

      try {

        // Create a copy of the buffer. The `decodeAudioData` method
        // detaches the buffer when complete, preventing reuse.
        const bufferCopy = buffer.slice( 0 );

        const context = AudioContext.getContext();

        const decodeUrl = url + '#decode';
        scope.manager.itemStart( decodeUrl ); // prevent loading manager from completing too early, see #33378

        context.decodeAudioData( bufferCopy, function ( audioBuffer ) {

          onLoad( audioBuffer );
          scope.manager.itemEnd( decodeUrl );

        } ).catch( function ( e ) {

          handleError( e );
          scope.manager.itemEnd( decodeUrl );

        } );

      } catch ( e ) {

        handleError( e );

      }

    }, onProgress, onError );

    function handleError( e: unknown ) {

      if ( onError ) {

        onError( e );

      } else {

        error( e );

      }

      scope.manager.itemError( url );

    }

  }

}
