// URL helpers for loaders; behaviour-identical to three.js LoaderUtils.
// Translated from three.js r187 src/loaders/LoaderUtils.js

export class LoaderUtils {

  /** Extracts the base URL (up to and including the last slash, or './') from the given URL. */
  static extractUrlBase( url: string ): string {

    const index = url.lastIndexOf( '/' );

    if ( index === - 1 ) return './';

    return url.slice( 0, index + 1 );

  }

  /** Resolves relative URLs against `path`; absolute, data and blob URLs are returned as is, invalid URLs give ''. */
  static resolveURL( url: string, path: string ): string {

    // Invalid URL
    if ( typeof url !== 'string' || url === '' ) return '';

    // Host Relative URL
    if ( /^https?:\/\//i.test( path ) && /^\//.test( url ) ) {

      path = path.replace( /(^https?:\/\/[^\/]+).*/i, '$1' );

    }

    // Absolute URL http://,https://,//
    if ( /^(https?:)?\/\//i.test( url ) ) return url;

    // Data URI
    if ( /^data:.*,.*$/i.test( url ) ) return url;

    // Blob URL
    if ( /^blob:.*$/i.test( url ) ) return url;

    // Relative URL
    return path + url;

  }

}
