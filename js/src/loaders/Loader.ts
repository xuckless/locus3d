// Abstract base class of all loaders (path, credentials, request header, priority, cache mode); behaviour-identical to three.js Loader.
// Translated from three.js r187 src/loaders/Loader.js

import { DefaultLoadingManager } from './LoadingManager.ts';
import type { LoadingManager } from './LoadingManager.ts';

// Set by the three.js devtools extension; its presence makes every new loader announce itself.
declare const __THREE_DEVTOOLS__: { dispatchEvent( event: Event ): boolean } | undefined;

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Loader<TData = unknown, TUrl = string> {
  manager: LoadingManager;
  /** The crossOrigin string to implement CORS for loading the url from a different domain that allows CORS. */
  crossOrigin: string;
  /** Whether the XMLHttpRequest uses credentials. */
  withCredentials: boolean;
  /** The base path from which the asset will be loaded. */
  path: string;
  /** The base path from which additional resources like textures will be loaded. */
  resourcePath: string;
  /** The request header used in HTTP requests. */
  requestHeader: { [header: string]: string };
  /** The request priority hint. Image loaders use `HTMLImageElement.fetchPriority`. */
  priority: 'high' | 'low' | 'auto';
  /** The HTTP cache mode passed to `fetch()`; does not affect `Cache` or loaders using `HTMLImageElement`. */
  cache: 'default' | 'no-store' | 'reload' | 'no-cache' | 'force-cache';
}

export class Loader<TData = unknown, TUrl = string> {

  /** The default material name used by loaders when creating materials for loaded 3D objects (not every loader honors it). */
  static DEFAULT_MATERIAL_NAME = '__DEFAULT';

  constructor( manager?: LoadingManager ) {

    this.manager = ( manager !== undefined ) ? manager : DefaultLoadingManager;

    this.crossOrigin = 'anonymous';

    this.withCredentials = false;

    this.path = '';

    this.resourcePath = '';

    this.requestHeader = {};

    this.priority = 'auto';

    this.cache = 'default';

    if ( typeof __THREE_DEVTOOLS__ !== 'undefined' ) {

      __THREE_DEVTOOLS__.dispatchEvent( new CustomEvent( 'observe', { detail: this } ) );

    }

  }

  /** Implemented by concrete loaders: loads the asset at `url`. */
  load( url: TUrl, onLoad: ( data: TData ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): void;
  load( /* url, onLoad, onProgress, onError */ ): void {}

  /** A async version of `load`. */
  loadAsync( url: TUrl, onProgress?: ( event: ProgressEvent ) => void ): Promise<TData> {

    const scope = this;

    return new Promise( function ( resolve, reject ) {

      scope.load( url, resolve, onProgress, reject );

    } );

  }

  /** Implemented by concrete loaders: parses the asset into three.js entities (installed on the prototype below). */
  parse?( data: unknown ): unknown;

  setCrossOrigin( crossOrigin: string ): this {

    this.crossOrigin = crossOrigin;
    return this;

  }

  setWithCredentials( value: boolean ): this {

    this.withCredentials = value;
    return this;

  }

  setPath( path: string ): this {

    this.path = path;
    return this;

  }

  setResourcePath( resourcePath: string ): this {

    this.resourcePath = resourcePath;
    return this;

  }

  setRequestHeader( requestHeader: { [header: string]: string } ): this {

    this.requestHeader = requestHeader;
    return this;

  }

  setPriority( value: 'high' | 'low' | 'auto' ): this {

    this.priority = value;
    return this;

  }

  setCache( value: 'default' | 'no-store' | 'reload' | 'no-cache' | 'force-cache' ): this {

    this.cache = value;
    return this;

  }

  /** Can be implemented in loaders for aborting ongoing requests. */
  abort(): this {

    return this;

  }

}

// `parse` exists at runtime on every loader, but @types/three declares it only on the concrete loaders, so the base type leaves it optional.
// A class method cannot be optional, hence the prototype definition (same attributes as a class method).
Object.defineProperty( Loader.prototype, 'parse', { value: function parse( /* data */ ) {}, writable: true, enumerable: false, configurable: true } );
