// Image helpers: data-URL export and sRGB-to-linear conversion for DOM images and raw image data; behaviour-identical to three.js ImageUtils.
// Translated from three.js r187 src/extras/ImageUtils.js

import { createElementNS, warn } from '../utils.ts';
import { SRGBToLinear } from '../math/ColorManagement.ts';
import type { ImageDataLike } from './ExtrasInterfaces.ts';

let _canvas: HTMLCanvasElement | undefined;

export class ImageUtils {

  static getDataURL( image: HTMLImageElement | HTMLCanvasElement | CanvasImageSource | ImageBitmap | ImageData, type = 'image/png' ): string {

    if ( /^data:/i.test( ( image as HTMLImageElement ).src ) ) {

      return ( image as HTMLImageElement ).src;

    }

    if ( typeof HTMLCanvasElement === 'undefined' ) {

      return ( image as HTMLImageElement ).src;

    }

    let canvas;

    if ( image instanceof HTMLCanvasElement ) {

      canvas = image;

    } else {

      if ( _canvas === undefined ) _canvas = createElementNS( 'canvas' );

      _canvas.width = ( image as HTMLImageElement ).width;
      _canvas.height = ( image as HTMLImageElement ).height;

      const context = _canvas.getContext( '2d' )!;

      if ( image instanceof ImageData ) {

        context.putImageData( image, 0, 0 );

      } else {

        context.drawImage( image as CanvasImageSource, 0, 0, ( image as HTMLImageElement ).width, ( image as HTMLImageElement ).height );

      }

      canvas = _canvas;

    }

    return canvas.toDataURL( type );

  }

  static sRGBToLinear( image: HTMLImageElement | HTMLCanvasElement | ImageBitmap ): HTMLCanvasElement;
  static sRGBToLinear( image: ImageData ): { data: ImageData[ 'data' ]; width: ImageData[ 'width' ]; height: ImageData[ 'height' ] };
  static sRGBToLinear( image: HTMLImageElement | HTMLCanvasElement | ImageBitmap | ImageData ): HTMLCanvasElement | { data: ImageData[ 'data' ]; width: number; height: number } {

    if ( ( typeof HTMLImageElement !== 'undefined' && image instanceof HTMLImageElement ) ||
      ( typeof HTMLCanvasElement !== 'undefined' && image instanceof HTMLCanvasElement ) ||
      ( typeof ImageBitmap !== 'undefined' && image instanceof ImageBitmap ) ) {

      const canvas = createElementNS( 'canvas' );

      canvas.width = image.width;
      canvas.height = image.height;

      const context = canvas.getContext( '2d' )!;
      context.drawImage( image, 0, 0, image.width, image.height );

      const imageData = context.getImageData( 0, 0, image.width, image.height );
      const data = imageData.data;

      for ( let i = 0; i < data.length; i ++ ) {

        data[ i ] = SRGBToLinear( data[ i ]! / 255 ) * 255;

      }

      context.putImageData( imageData, 0, 0 );

      return canvas;

    } else if ( ( image as ImageDataLike ).data ) {

      const data = ( image as ImageDataLike ).data.slice( 0 ) as ImageDataLike[ 'data' ];

      for ( let i = 0; i < data.length; i ++ ) {

        if ( data instanceof Uint8Array || data instanceof Uint8ClampedArray ) {

          data[ i ] = Math.floor( SRGBToLinear( data[ i ]! / 255 ) * 255 );

        } else {

          // assuming float
          data[ i ] = SRGBToLinear( data[ i ]! );

        }

      }

      return {
        data: data as ImageData[ 'data' ],
        width: image.width,
        height: image.height
      };

    } else {

      warn( 'ImageUtils.sRGBToLinear(): Unsupported image type. No color space conversion applied.' );
      return image as HTMLCanvasElement;

    }

  }

}
