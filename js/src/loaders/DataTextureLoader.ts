// Abstract base for loaders that parse a binary file into a DataTexture (subclasses implement `parse`); behaviour-identical to three.js DataTextureLoader.
// Translated from three.js r187 src/loaders/DataTextureLoader.js

import { LinearFilter, LinearMipmapLinearFilter, ClampToEdgeWrapping } from '../constants.ts';
import { FileLoader } from './FileLoader.ts';
import { DataTexture } from '../textures/DataTexture.ts';
import type { DataTextureImageData } from '../textures/DataTexture.ts';
import type { CompressedTextureMipmap } from '../textures/CompressedTexture.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import type { DataTextureLoaderTexData } from './LoaderInterfaces.ts';
import { error } from '../utils.ts';

export abstract class DataTextureLoader extends Loader<DataTexture> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  /** Implemented by concrete loaders: parses the file bytes into texture data. */
  abstract override parse( buffer: ArrayBuffer ): DataTextureLoaderTexData;

  override load( url: string, onLoad?: ( data: DataTexture, texData: DataTextureLoaderTexData ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): DataTexture {

    const scope = this;

    const texture = new DataTexture();

    const loader = new FileLoader<ArrayBuffer>( this.manager );
    loader.setPriority( this.priority );
    loader.setCache( this.cache );
    loader.setResponseType( 'arraybuffer' );
    loader.setRequestHeader( this.requestHeader );
    loader.setPath( this.path );
    loader.setWithCredentials( scope.withCredentials );
    loader.load( url, function ( buffer ) {

      let texData;

      try {

        texData = scope.parse( buffer );

      } catch ( e ) {

        if ( onError !== undefined ) {

          onError( e );

        } else {

          error( e );

        }

        return;

      }

      scope._applyTexData( texture, texData );

      if ( onLoad ) onLoad( texture, texData );

    }, onProgress, onError );


    return texture;

  }

  /** Parses `buffer` into a texture synchronously (no network). */
  createDataTexture( buffer: ArrayBuffer ): DataTexture {

    const texture = new DataTexture();

    this._applyTexData( texture, this.parse( buffer ) );

    return texture;

  }

  /** Copies the parsed file data onto `texture`. */
  _applyTexData( texture: DataTexture, texData: DataTextureLoaderTexData ): void {

    if ( texData.image !== undefined ) {

      texture.image = texData.image;

    } else if ( texData.data !== undefined ) {

      texture.image.width = texData.width as number;
      texture.image.height = texData.height as number;
      texture.image.data = texData.data as DataTextureImageData[ 'data' ];

    }

    texture.wrapS = texData.wrapS !== undefined ? texData.wrapS : ClampToEdgeWrapping;
    texture.wrapT = texData.wrapT !== undefined ? texData.wrapT : ClampToEdgeWrapping;

    texture.magFilter = texData.magFilter !== undefined ? texData.magFilter : LinearFilter;
    texture.minFilter = texData.minFilter !== undefined ? texData.minFilter : LinearFilter;

    texture.anisotropy = texData.anisotropy !== undefined ? texData.anisotropy : 1;

    if ( texData.colorSpace !== undefined ) {

      texture.colorSpace = texData.colorSpace;

    }

    if ( texData.flipY !== undefined ) {

      texture.flipY = texData.flipY;

    }

    if ( texData.format !== undefined ) {

      texture.format = texData.format;

    }

    if ( texData.type !== undefined ) {

      texture.type = texData.type;

    }

    if ( texData.mipmaps !== undefined ) {

      texture.mipmaps = texData.mipmaps as CompressedTextureMipmap[];
      texture.minFilter = LinearMipmapLinearFilter; // presumably...

    }

    if ( texData.mipmapCount === 1 ) {

      texture.minFilter = LinearFilter;

    }

    if ( texData.generateMipmaps !== undefined ) {

      texture.generateMipmaps = texData.generateMipmaps;

    }

    texture.needsUpdate = true;

  }

}
