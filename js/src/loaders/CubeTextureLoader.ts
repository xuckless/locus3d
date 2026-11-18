// Loads six images into a CubeTexture; behaviour-identical to three.js CubeTextureLoader.
// Translated from three.js r187 src/loaders/CubeTextureLoader.js

import { ImageLoader } from './ImageLoader.ts';
import { CubeTexture } from '../textures/CubeTexture.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import { SRGBColorSpace } from '../constants.ts';

export class CubeTextureLoader extends Loader<CubeTexture, readonly string[]> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  override load( urls: readonly string[], onLoad?: ( data: CubeTexture ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): CubeTexture {

    const texture = new CubeTexture();
    texture.colorSpace = SRGBColorSpace;

    const loader = new ImageLoader( this.manager );
    loader.setPriority( this.priority );
    loader.setCache( this.cache );
    loader.setCrossOrigin( this.crossOrigin );
    loader.setPath( this.path );

    let loaded = 0;

    function loadTexture( i: number ) {

      loader.load( urls[ i ]!, function ( image ) {

        texture.images[ i ] = image;

        loaded ++;

        if ( loaded === 6 ) {

          texture.needsUpdate = true;

          if ( onLoad ) onLoad( texture );

        }

      }, undefined, onError );

    }

    for ( let i = 0; i < urls.length; ++ i ) {

      loadTexture( i );

    }

    return texture;

  }

}
