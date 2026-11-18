// Tracks pending and finished loads and hands out the URL modifier and per-extension loaders; behaviour-identical to three.js LoadingManager.
// Translated from three.js r187 src/loaders/LoadingManager.js

import type { Loader } from './Loader.ts';

// Merged declaration: the members are typed here (not as class fields) so the constructor controls own-key order.
export interface LoadingManager {
  /** Executes when an item starts loading (first item since the last completion). */
  onStart: ( ( url: string, loaded: number, total: number ) => void ) | undefined;
  /** Executes when all items have been loaded. */
  onLoad: () => void;
  /** Executes when single items have been loaded. */
  onProgress: ( url: string, loaded: number, total: number ) => void;
  /** Executes when an error occurs. */
  onError: ( url: string ) => void;
  /** Used for aborting ongoing requests in loaders using this manager. */
  // Optional only so a THREE.LoadingManager (whose typings hide this private field) stays assignable; the constructor always sets it.
  _abortController?: AbortController | null;
  /** Called by a loader when it starts loading an item. */
  itemStart: ( url: string ) => void;
  /** Called by a loader when it ended loading an item. */
  itemEnd: ( url: string ) => void;
  /** Called by a loader when it encounters an error loading an item. */
  itemError: ( url: string ) => void;
  /** Resolves a URL through the URL modifier (if any), after NFC normalisation. */
  resolveURL: ( url: string ) => string;
  /** Sets the callback that gets each resource URL before a request is sent. */
  setURLModifier: ( transform?: ( url: string ) => string ) => this;
  /** Registers a loader for URLs matching `regex`. */
  addHandler: ( regex: RegExp, loader: Loader ) => this;
  /** Removes the loader registered for `regex`. */
  removeHandler: ( regex: RegExp ) => this;
  /** The loader registered for `file`, or null. */
  getHandler: ( file: string ) => Loader | null;
  /** Aborts ongoing requests of loaders using this manager. */
  abort: () => this;
}

export class LoadingManager {

  constructor( onLoad?: () => void, onProgress?: ( url: string, loaded: number, total: number ) => void, onError?: ( url: string ) => void ) {

    const scope = this;

    let isLoading = false;
    let itemsLoaded = 0;
    let itemsTotal = 0;
    let urlModifier: ( ( url: string ) => string ) | undefined = undefined;
    const handlers: unknown[] = [];

    // Refer to #5689 for the reason why we don't set .onStart
    // in the constructor

    this.onStart = undefined;

    this.onLoad = onLoad as () => void;
    this.onProgress = onProgress as ( url: string, loaded: number, total: number ) => void;
    this.onError = onError as ( url: string ) => void;

    this._abortController = null;

    this.itemStart = function ( url: string ): void {

      itemsTotal ++;

      if ( isLoading === false ) {

        if ( scope.onStart !== undefined ) {

          scope.onStart( url, itemsLoaded, itemsTotal );

        }

      }

      isLoading = true;

    };

    this.itemEnd = function ( url: string ): void {

      itemsLoaded ++;

      if ( scope.onProgress !== undefined ) {

        scope.onProgress( url, itemsLoaded, itemsTotal );

      }

      if ( itemsLoaded === itemsTotal ) {

        isLoading = false;

        if ( scope.onLoad !== undefined ) {

          scope.onLoad();

        }

      }

    };

    this.itemError = function ( url: string ): void {

      if ( scope.onError !== undefined ) {

        scope.onError( url );

      }

    };

    this.resolveURL = function ( url: string ): string {

      // Normalize to NFC so that Unicode URIs (e.g. from glTF)
      // are percent-encoded correctly per RFC 3987.

      url = url.normalize( 'NFC' );

      if ( urlModifier ) {

        return urlModifier( url );

      }

      return url;

    };

    this.setURLModifier = function ( this: LoadingManager, transform?: ( url: string ) => string ) {

      urlModifier = transform;

      return this as never;

    };

    this.addHandler = function ( this: LoadingManager, regex: RegExp, loader: Loader ) {

      handlers.push( regex, loader );

      return this as never;

    };

    this.removeHandler = function ( this: LoadingManager, regex: RegExp ) {

      const index = handlers.indexOf( regex );

      if ( index !== - 1 ) {

        handlers.splice( index, 2 );

      }

      return this as never;

    };

    this.getHandler = function ( file: string ): Loader | null {

      for ( let i = 0, l = handlers.length; i < l; i += 2 ) {

        const regex = handlers[ i ] as RegExp;
        const loader = handlers[ i + 1 ] as Loader;

        if ( regex.global ) regex.lastIndex = 0; // see #17920

        if ( regex.test( file ) ) {

          return loader;

        }

      }

      return null;

    };

    this.abort = function ( this: LoadingManager ) {

      this.abortController.abort();
      this._abortController = null;

      return this as never;

    };

  }

  // TODO: Revert this back to a single member variable once this issue has been fixed
  // https://github.com/cloudflare/workerd/issues/3657

  /** Used for aborting ongoing requests in loaders using this manager. */
  get abortController(): AbortController {

    if ( ! this._abortController ) {

      this._abortController = new AbortController();

    }

    return this._abortController;

  }

}

/** The global default loading manager used by loaders created without one. */
export const DefaultLoadingManager = /*@__PURE__*/ new LoadingManager();
