// Simple file cache used by FileLoader (off until `Cache.enabled = true`); behaviour-identical to three.js Cache.
// Translated from three.js r187 src/loaders/Cache.js

/** A dictionary of cached files; blob: URLs are never cached. */
export const Cache = {

  /** Whether caching is enabled or not. */
  enabled: false,

  /** A dictionary that holds cached files. */
  files: {} as any,

  /** Adds a cache entry; an existing key is overwritten. */
  add: function ( key: string, file: any ): void {

    if ( this.enabled === false ) return;

    if ( isBlobURL( key ) ) return;

    // log( 'Cache', 'Adding key:', key );

    this.files[ key ] = file;

  },

  /** Gets the cached value for the given key (`undefined` if absent). */
  get: function ( key: string ): any {

    if ( this.enabled === false ) return;

    if ( isBlobURL( key ) ) return;

    // log( 'Cache', 'Checking key:', key );

    return this.files[ key ];

  },

  /** Removes the cached file associated with the given key. */
  remove: function ( key: string ): void {

    delete this.files[ key ];

  },

  /** Removes all values from the cache. */
  clear: function (): void {

    this.files = {};

  }

};

/** Whether the cache key (after its `type:` identifier) is a blob: URL. */
function isBlobURL( key: string ): boolean {

  try {

    const urlString = key.slice( key.indexOf( ':' ) + 1 ); // remove type identifier

    const url = new URL( urlString );
    return url.protocol === 'blob:';

  } catch ( e ) {

    // If the string is not a valid URL, it throws an error
    return false;

  }

}
