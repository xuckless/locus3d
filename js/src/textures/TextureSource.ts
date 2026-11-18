// Decouples texture data from the texture definition so several textures can share one data source; behaviour-identical to three.js TextureSource (and its deprecated alias Source).
// Translated from three.js r187 src/textures/TextureSource.js

import { ImageUtils } from '../extras/ImageUtils.ts';
import { generateUUID } from '../math/MathUtils.ts';
import type { Vector3 } from '../math/Vector3.ts';
import { warn, warnOnce } from '../utils.ts';
import type { TextureSerializationMeta } from './TexturesInterfaces.ts';

let _sourceId = 0;

export type SerializedImage =
  | string
  | {
    data: number[];
    width: number;
    height: number;
    type: string;
  };

export interface TextureSourceJSON {
  uuid: string;
  url: SerializedImage | SerializedImage[];
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface TextureSource<TData> {
  readonly id: number;
  uuid: string;
  data: TData;
  dataReady: boolean;
  version: number;
}

export class TextureSource<TData> {

  declare readonly isTextureSource: true;

  constructor( data: TData = null as TData ) {

    this.isTextureSource = true;

    Object.defineProperty( this, 'id', { value: _sourceId ++ } );

    this.uuid = generateUUID();

    this.data = data;

    this.dataReady = true;

    this.version = 0;

  }

  getSize( target: Vector3 ): Vector3 {

    const data = this.data as any;

    if ( ( typeof HTMLVideoElement !== 'undefined' ) && ( data instanceof HTMLVideoElement ) ) {

      target.set( data.videoWidth, data.videoHeight, 0 );

    } else if ( ( typeof VideoFrame !== 'undefined' ) && ( data instanceof VideoFrame ) ) {

      target.set( data.displayWidth, data.displayHeight, 0 );

    } else if ( data !== null ) {

      target.set( data.width || 0, data.height || 0, data.depth || 0 );

    } else {

      target.set( 0, 0, 0 );

    }

    return target;

  }

  set needsUpdate( value: boolean ) {

    if ( value === true ) this.version ++;

  }

  toJSON( meta?: string | {} ): TextureSourceJSON {

    const isRootObject = ( meta === undefined || typeof meta === 'string' );

    if ( ! isRootObject && ( meta as TextureSerializationMeta ).images[ this.uuid ] !== undefined ) {

      return ( meta as TextureSerializationMeta ).images[ this.uuid ] as TextureSourceJSON;

    }

    const output: TextureSourceJSON = {
      uuid: this.uuid,
      url: ''
    };

    const data = this.data as any;

    if ( data !== null ) {

      let url;

      if ( Array.isArray( data ) ) {

        // cube texture

        url = [];

        for ( let i = 0, l = data.length; i < l; i ++ ) {

          if ( data[ i ].isDataTexture ) {

            url.push( serializeImage( data[ i ].image ) );

          } else {

            url.push( serializeImage( data[ i ] ) );

          }

        }

      } else {

        // texture

        url = serializeImage( data );

      }

      output.url = url;

    }

    if ( ! isRootObject ) {

      ( meta as TextureSerializationMeta ).images[ this.uuid ] = output;

    }

    return output;

  }

}

function serializeImage( image: any ): SerializedImage {

  if ( ( typeof HTMLImageElement !== 'undefined' && image instanceof HTMLImageElement ) ||
    ( typeof HTMLCanvasElement !== 'undefined' && image instanceof HTMLCanvasElement ) ||
    ( typeof ImageBitmap !== 'undefined' && image instanceof ImageBitmap ) ) {

    // default images

    return ImageUtils.getDataURL( image );

  } else {

    if ( image.data ) {

      // images of DataTexture

      return {
        data: Array.from( image.data ),
        width: image.width,
        height: image.height,
        type: image.data.constructor.name
      };

    } else {

      warn( 'Texture: Unable to serialize Texture.' );
      return {} as SerializedImage;

    }

  }

}


/** @deprecated since r186. Use {@link TextureSource} instead. `Source` has been renamed to `TextureSource`. */
export class Source<TData> extends TextureSource<TData> {

  declare readonly isSource: true;

  constructor( data: TData = null as TData ) {

    warnOnce( 'Source: "Source" has been renamed to "TextureSource". Please update your code to use "THREE.TextureSource" instead.' ); // @deprecated, r186

    super( data );

    this.isSource = true;

  }

}
