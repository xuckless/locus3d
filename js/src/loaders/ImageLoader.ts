// Loads an image through an HTMLImageElement, with a Cache entry that lets concurrent loads of one URL share the element; behaviour-identical to three.js ImageLoader.
// Translated from three.js r187 src/loaders/ImageLoader.js

import { Cache } from './Cache.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import { createElementNS } from '../utils.ts';

interface PendingCallbacks {
  onLoad: ( ( data: HTMLImageElement ) => void ) | undefined;
  onError: ( ( err: unknown ) => void ) | undefined;
}

// Callbacks of loads that joined an image still being fetched, keyed by that image.
const _loading = new WeakMap<HTMLImageElement, PendingCallbacks[]>();

export class ImageLoader extends Loader<HTMLImageElement> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  override load( url: string, onLoad?: ( data: HTMLImageElement ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): HTMLImageElement {

    if ( this.path !== undefined ) url = this.path + url;

    url = this.manager.resolveURL( url );

    const scope = this;

    const cached = Cache.get( `image:${url}` ) as HTMLImageElement | undefined;

    if ( cached !== undefined ) {

      if ( cached.complete === true ) {

        scope.manager.itemStart( url );

        setTimeout( function () {

          if ( onLoad ) onLoad( cached );

          scope.manager.itemEnd( url );

        }, 0 );

      } else {

        let arr = _loading.get( cached );

        if ( arr === undefined ) {

          arr = [];
          _loading.set( cached, arr );

        }

        arr.push( { onLoad, onError } );

      }

      return cached;

    }

    const image = createElementNS( 'img' );

    function onImageLoad( this: HTMLImageElement ) {

      removeEventListeners();

      if ( onLoad ) onLoad( this );

      //

      const callbacks = _loading.get( this ) || [];

      for ( let i = 0; i < callbacks.length; i ++ ) {

        const callback = callbacks[ i ]!;
        if ( callback.onLoad ) callback.onLoad( this );

      }

      _loading.delete( this );

      scope.manager.itemEnd( url );

    }

    function onImageError( this: HTMLImageElement, event: Event ) {

      removeEventListeners();

      if ( onError ) onError( event );

      Cache.remove( `image:${url}` );

      //

      const callbacks = _loading.get( this ) || [];

      for ( let i = 0; i < callbacks.length; i ++ ) {

        const callback = callbacks[ i ]!;
        if ( callback.onError ) callback.onError( event );

      }

      _loading.delete( this );


      scope.manager.itemError( url );
      scope.manager.itemEnd( url );

    }

    function removeEventListeners() {

      image.removeEventListener( 'load', onImageLoad, false );
      image.removeEventListener( 'error', onImageError, false );

    }

    image.addEventListener( 'load', onImageLoad, false );
    image.addEventListener( 'error', onImageError, false );

    if ( url.slice( 0, 5 ) !== 'data:' ) {

      if ( this.crossOrigin !== undefined ) image.crossOrigin = this.crossOrigin;

    }

    Cache.add( `image:${url}`, image );
    scope.manager.itemStart( url );

    image.fetchPriority = this.priority;
    image.src = url;

    return image;

  }

}
