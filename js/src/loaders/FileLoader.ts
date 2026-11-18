// Loads a file with fetch (progress via a tee'd stream, duplicate in-flight requests share one fetch); behaviour-identical to three.js FileLoader.
// Translated from three.js r187 src/loaders/FileLoader.js

import { Cache } from './Cache.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import { warn } from '../utils.ts';

interface LoadingCallbacks<TData> {
  onLoad: ( ( data: TData ) => void ) | undefined;
  onProgress: ( ( event: ProgressEvent ) => void ) | undefined;
  onError: ( ( err: unknown ) => void ) | undefined;
}

// In-flight requests by URL; later load() calls of the same URL join the first request's callbacks.
const loading: Record<string, LoadingCallbacks<never>[] | undefined> = {};

/** Thrown into onError when a response is neither 200 nor 0; carries the response. */
class HttpError extends Error {

  response: Response;

  constructor( message: string, response: Response ) {

    super( message );
    this.response = response;

  }

}

export class FileLoader<TData = string | ArrayBuffer> extends Loader<TData> {

  /** The expected mime type (used for 'document' responses and charset sniffing). */
  declare mimeType: string;
  /** The expected response type: '', 'arraybuffer', 'blob', 'document' or 'json'. */
  declare responseType: string;
  // Optional only so a THREE loader (whose typings hide this private field) stays assignable; the constructor always sets it.
  declare _abortController?: AbortController;

  constructor( manager?: LoadingManager ) {

    super( manager );

    this.mimeType = '';

    this.responseType = '';

    this._abortController = new AbortController();

  }

  override load( url: string, onLoad?: ( data: TData ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): void {

    if ( url === undefined ) url = '';

    if ( this.path !== undefined ) url = this.path + url;

    url = this.manager.resolveURL( url );

    const cached = Cache.get( `file:${url}` );

    if ( cached !== undefined ) {

      this.manager.itemStart( url );

      setTimeout( () => {

        if ( onLoad ) onLoad( cached );

        this.manager.itemEnd( url );

      }, 0 );

      return;

    }

    // Check if request is duplicate

    if ( loading[ url ] !== undefined ) {

      loading[ url ]!.push( {

        onLoad: onLoad,
        onProgress: onProgress,
        onError: onError

      } as LoadingCallbacks<never> );

      return;

    }

    // Initialise array for duplicate requests
    loading[ url ] = [];

    loading[ url ]!.push( {
      onLoad: onLoad,
      onProgress: onProgress,
      onError: onError,
    } as LoadingCallbacks<never> );

    // create request
    const req = new Request( url, {
      headers: new Headers( this.requestHeader ),
      credentials: this.withCredentials ? 'include' : 'same-origin',
      priority: this.priority,
      cache: this.cache,
      signal: ( typeof AbortSignal.any === 'function' ) ? AbortSignal.any( [ this._abortController!.signal, this.manager.abortController.signal ] ) : this._abortController!.signal
    } );

    // record states ( avoid data race )
    const mimeType = this.mimeType;
    const responseType = this.responseType;

    // start the fetch
    fetch( req )
      .then( response => {

        if ( response.status === 200 || response.status === 0 ) {

          // Some browsers return HTTP Status 0 when using non-http protocol
          // e.g. 'file://' or 'data://'. Handle as success.

          if ( response.status === 0 ) {

            warn( 'FileLoader: HTTP Status 0 received.' );

          }

          // Workaround: Checking if response.body === undefined for Alipay browser #23548

          if ( typeof ReadableStream === 'undefined' || response.body === undefined || response.body!.getReader === undefined ) {

            return response;

          }

          const callbacks = loading[ url ]!;
          const reader = response.body!.getReader();

          // Nginx needs X-File-Size check
          // https://serverfault.com/questions/482875/why-does-nginx-remove-content-length-header-for-chunked-content
          const contentLength = response.headers.get( 'X-File-Size' ) || response.headers.get( 'Content-Length' );
          const total = contentLength ? parseInt( contentLength ) : 0;
          const lengthComputable = total !== 0;
          let loaded = 0;

          // periodically read data into the new stream tracking while download progress
          const stream = new ReadableStream( {
            start( controller ) {

              readData();

              function readData() {

                reader.read().then( ( { done, value } ) => {

                  if ( done ) {

                    controller.close();

                  } else {

                    loaded += value.byteLength;

                    const event = new ProgressEvent( 'progress', { lengthComputable, loaded, total } );
                    for ( let i = 0, il = callbacks.length; i < il; i ++ ) {

                      const callback = callbacks[ i ]!;
                      if ( callback.onProgress ) callback.onProgress( event );

                    }

                    controller.enqueue( value );
                    readData();

                  }

                }, ( e ) => {

                  controller.error( e );

                } );

              }

            }

          } );

          return new Response( stream );

        } else {

          throw new HttpError( `fetch for "${response.url}" responded with ${response.status}: ${response.statusText}`, response );

        }

      } )
      .then( response => {

        switch ( responseType ) {

          case 'arraybuffer':

            return response.arrayBuffer();

          case 'blob':

            return response.blob();

          case 'document':

            return response.text()
              .then( text => {

                const parser = new DOMParser();
                return parser.parseFromString( text, mimeType as DOMParserSupportedType );

              } );

          case 'json':

            return response.json();

          default:

            if ( mimeType === '' ) {

              return response.text();

            } else {

              // sniff encoding
              const re = /charset="?([^;"\s]*)"?/i;
              const exec = re.exec( mimeType );
              const label = exec && exec[ 1 ] ? exec[ 1 ].toLowerCase() : undefined;
              const decoder = new TextDecoder( label );
              return response.arrayBuffer().then( ab => decoder.decode( ab ) );

            }

        }

      } )
      .then( data => {

        // Add to cache only on HTTP success, so that we do not cache
        // error response bodies as proper responses to requests.
        Cache.add( `file:${url}`, data );

        const callbacks = loading[ url ]!;
        delete loading[ url ];

        for ( let i = 0, il = callbacks.length; i < il; i ++ ) {

          const callback = callbacks[ i ]!;
          if ( callback.onLoad ) callback.onLoad( data as never );

        }

      } )
      .catch( err => {

        // Abort errors and other errors are handled the same

        const callbacks = loading[ url ];

        if ( callbacks === undefined ) {

          // When onLoad was called and url was deleted in `loading`
          this.manager.itemError( url );
          throw err;

        }

        delete loading[ url ];

        for ( let i = 0, il = callbacks.length; i < il; i ++ ) {

          const callback = callbacks[ i ]!;
          if ( callback.onError ) callback.onError( err );

        }

        this.manager.itemError( url );

      } )
      .finally( () => {

        this.manager.itemEnd( url );

      } );

    this.manager.itemStart( url );

  }

  /** Sets the expected response type ('', 'arraybuffer', 'blob', 'document' or 'json'). */
  setResponseType( value: string ): this {

    this.responseType = value;
    return this;

  }

  /** Sets the expected mime type of the response. */
  setMimeType( value: string ): this {

    this.mimeType = value;
    return this;

  }

  override abort(): this {

    this._abortController!.abort();
    this._abortController = new AbortController();

    return this;

  }

}
