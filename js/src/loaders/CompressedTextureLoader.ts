// Abstract base for loaders that parse compressed texture files (DDS, KTX, PVR) into a CompressedTexture; behaviour-identical to three.js CompressedTextureLoader.
// Translated from three.js r187 src/loaders/CompressedTextureLoader.js

import { LinearFilter } from '../constants.ts';
import type { CompressedPixelFormat } from '../constants.ts';
import { FileLoader } from './FileLoader.ts';
import { CompressedTexture } from '../textures/CompressedTexture.ts';
import type { CompressedTextureMipmap } from '../textures/CompressedTexture.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import type { CompressedFaceImage, CompressedTextureLoaderTexData } from './LoaderInterfaces.ts';

export class CompressedTextureLoader extends Loader<CompressedTexture> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  override load( url: string, onLoad?: ( data: CompressedTexture ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): CompressedTexture {

    const scope = this;

    const images: CompressedFaceImage[] = [];

    // The image is a single { width, height } or, for cube maps, an array of faces; it is typed loosely here and cast where it is assigned.
    const texture = new CompressedTexture<CompressedFaceImage>( undefined, undefined as never, undefined as never );

    const loader = new FileLoader<ArrayBuffer>( this.manager );
    loader.setPriority( this.priority );
    loader.setCache( this.cache );
    loader.setPath( this.path );
    loader.setResponseType( 'arraybuffer' );
    loader.setRequestHeader( this.requestHeader );
    loader.setWithCredentials( scope.withCredentials );

    let loaded = 0;

    // `parse( buffer, loadMipmaps )` is implemented by the concrete loaders (DDSLoader, KTXLoader, PVRLoader).
    const parse = ( buffer: ArrayBuffer ) => ( scope.parse as ( buffer: ArrayBuffer, loadMipmaps: boolean ) => CompressedTextureLoaderTexData ).call( scope, buffer, true );

    function loadTexture( i: number ) {

      loader.load( ( url as unknown as string[] )[ i ]!, function ( buffer ) {

        const texDatas = parse( buffer );

        images[ i ] = {
          width: texDatas.width,
          height: texDatas.height,
          format: texDatas.format as CompressedPixelFormat,
          mipmaps: texDatas.mipmaps as CompressedTextureMipmap[]
        };

        loaded += 1;

        if ( loaded === 6 ) {

          if ( texDatas.mipmapCount === 1 ) texture.minFilter = LinearFilter;

          texture.image = images as unknown as CompressedFaceImage;
          texture.format = texDatas.format as CompressedPixelFormat;
          texture.needsUpdate = true;

          if ( onLoad ) onLoad( texture as unknown as CompressedTexture );

        }

      }, onProgress, onError );

    }

    if ( Array.isArray( url ) ) {

      for ( let i = 0, il = url.length; i < il; ++ i ) {

        loadTexture( i );

      }

    } else {

      // compressed cubemap texture stored in a single DDS file

      loader.load( url, function ( buffer ) {

        const texDatas = parse( buffer );

        if ( texDatas.isCubemap ) {

          const faces = texDatas.mipmaps.length / texDatas.mipmapCount;

          for ( let f = 0; f < faces; f ++ ) {

            images[ f ] = { mipmaps: [] };

            for ( let i = 0; i < texDatas.mipmapCount; i ++ ) {

              images[ f ]!.mipmaps!.push( texDatas.mipmaps[ f * texDatas.mipmapCount + i ] as CompressedTextureMipmap );
              images[ f ]!.format = texDatas.format as CompressedPixelFormat;
              images[ f ]!.width = texDatas.width;
              images[ f ]!.height = texDatas.height;

            }

          }

          texture.image = images as unknown as CompressedFaceImage;

        } else {

          texture.image.width = texDatas.width;
          texture.image.height = texDatas.height;
          texture.mipmaps = texDatas.mipmaps as CompressedTextureMipmap[];

        }

        if ( texDatas.mipmapCount === 1 ) {

          texture.minFilter = LinearFilter;

        }

        texture.format = texDatas.format as CompressedPixelFormat;
        texture.needsUpdate = true;

        if ( onLoad ) onLoad( texture as unknown as CompressedTexture );

      }, onProgress, onError );

    }

    return texture as unknown as CompressedTexture;

  }

}
