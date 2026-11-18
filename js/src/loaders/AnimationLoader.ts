// Loads a JSON file of animation clips; behaviour-identical to three.js AnimationLoader.
// Translated from three.js r187 src/loaders/AnimationLoader.js

import { AnimationClip } from '../animation/AnimationClip.ts';
import type { AnimationClipJSON } from '../animation/AnimationClip.ts';
import { FileLoader } from './FileLoader.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import { error } from '../utils.ts';

export class AnimationLoader extends Loader<AnimationClip[]> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  override load( url: string, onLoad: ( data: AnimationClip[] ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): void {

    const scope = this;

    const loader = new FileLoader<string>( this.manager );
    loader.setPriority( this.priority );
    loader.setCache( this.cache );
    loader.setPath( this.path );
    loader.setRequestHeader( this.requestHeader );
    loader.setWithCredentials( this.withCredentials );
    loader.load( url, function ( text ) {

      try {

        onLoad( scope.parse( JSON.parse( text ) ) );

      } catch ( e ) {

        if ( onError ) {

          onError( e );

        } else {

          error( e );

        }

        scope.manager.itemError( url );

      }

    }, onProgress, onError );

  }

  /** Parses an array of AnimationClip JSON objects. */
  override parse( json: readonly unknown[] ): AnimationClip[] {

    const animations: AnimationClip[] = [];

    for ( let i = 0; i < json.length; i ++ ) {

      const clip = AnimationClip.parse( json[ i ] as AnimationClipJSON );

      animations.push( clip );

    }

    return animations;

  }

}
