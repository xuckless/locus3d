// Loads an image with fetch + createImageBitmap, caching the in-flight promise; behaviour-identical to three.js ImageBitmapLoader.
// Translated from three.js r187 src/loaders/ImageBitmapLoader.js

import { Cache } from './Cache.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import { warn } from '../utils.ts';

// Errors of cached promises, so a later load joining the same promise can report them.
const _errorMap = new WeakMap<object, unknown>();

export class ImageBitmapLoader extends Loader<ImageBitmap> {

  declare readonly isImageBitmapLoader: true;
  /** Options passed to `createImageBitmap` (colorSpaceConversion is always forced to 'none'). */
  declare options: ImageBitmapOptions;
  // Optional only so a THREE loader (whose typings hide this private field) stays assignable; the constructor always sets it.
  declare _abortController?: AbortController;

  constructor( manager?: LoadingManager ) {

    super( manager );

    this.isImageBitmapLoader = true;

    if ( typeof createImageBitmap === 'undefined' ) {

      warn( 'ImageBitmapLoader: createImageBitmap() not supported.' );

    }

    if ( typeof fetch === 'undefined' ) {

      warn( 'ImageBitmapLoader: fetch() not supported.' );

    }

    this.options = { premultiplyAlpha: 'none' };

    this._abortController = new AbortController();

  }

  /** Sets the options passed to `createImageBitmap`. */
  setOptions( options: ImageBitmapOptions ): this {

    this.options = options;

    return this;

  }

  override load( url: string, onLoad?: ( data: ImageBitmap ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): void {

    if ( url === undefined ) url = '';

    if ( this.path !== undefined ) url = this.path + url;

    url = this.manager.resolveURL( url );

    const scope = this;

    const cached = Cache.get( `image-bitmap:${url}` );

    if ( cached !== undefined ) {

      scope.manager.itemStart( url );

      // If cached is a promise, wait for it to resolve
      if ( cached.then ) {

        cached.then( ( imageBitmap: ImageBitmap ) => {

          // check if there is an error for the cached promise

          if ( _errorMap.has( cached ) === true ) {

            if ( onError ) onError( _errorMap.get( cached ) );

            scope.manager.itemError( url );
            scope.manager.itemEnd( url );

          } else {

            if ( onLoad ) onLoad( imageBitmap );

            scope.manager.itemEnd( url );

          }

        } );

        return;

      }

      // If cached is not a promise (i.e., it's already an imageBitmap)
      setTimeout( function () {

        if ( onLoad ) onLoad( cached );

        scope.manager.itemEnd( url );

      }, 0 );

      return;

    }

    const fetchOptions: RequestInit = {};
    fetchOptions.credentials = ( this.withCredentials || this.crossOrigin !== 'anonymous' ) ? 'include' : 'same-origin';
    fetchOptions.headers = this.requestHeader;
    fetchOptions.priority = this.priority;
    fetchOptions.cache = this.cache;
    fetchOptions.signal = ( typeof AbortSignal.any === 'function' ) ? AbortSignal.any( [ this._abortController!.signal, this.manager.abortController.signal ] ) : this._abortController!.signal;

    const promise: Promise<ImageBitmap | void> = fetch( url, fetchOptions ).then( function ( res ) {

      return res.blob();

    } ).then( function ( blob ) {

      return createImageBitmap( blob, Object.assign( {}, scope.options, { colorSpaceConversion: 'none' } ) );

    } ).then( function ( imageBitmap ) {

      Cache.add( `image-bitmap:${url}`, imageBitmap );

      if ( onLoad ) onLoad( imageBitmap );

      scope.manager.itemEnd( url );

      return imageBitmap; // see #34150

    } ).catch( function ( e ) {

      if ( onError ) onError( e );

      _errorMap.set( promise, e );

      Cache.remove( `image-bitmap:${url}` );

      scope.manager.itemError( url );
      scope.manager.itemEnd( url );

    } );

    Cache.add( `image-bitmap:${url}`, promise );
    scope.manager.itemStart( url );

  }

  override abort(): this {

    this._abortController!.abort();
    this._abortController = new AbortController();

    return this;

  }

}
