// Loads an image into a Texture; behaviour-identical to three.js TextureLoader.
// Translated from three.js r187 src/loaders/TextureLoader.js

import { ImageLoader } from './ImageLoader.ts';
import { Texture } from '../textures/Texture.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';

export class TextureLoader extends Loader<Texture<HTMLImageElement>> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  override load( url: string, onLoad?: ( data: Texture<HTMLImageElement> ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): Texture<HTMLImageElement> {

    const texture = new Texture<HTMLImageElement>();

    const loader = new ImageLoader( this.manager );
    loader.setPriority( this.priority );
    loader.setCache( this.cache );
    loader.setCrossOrigin( this.crossOrigin );
    loader.setPath( this.path );

    loader.load( url, function ( image ) {

      texture.image = image;
      texture.needsUpdate = true;

      if ( onLoad !== undefined ) {

        onLoad( texture );

      }

    }, onProgress, onError );

    return texture;

  }

}
