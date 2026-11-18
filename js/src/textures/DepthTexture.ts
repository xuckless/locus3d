// Texture holding depth (or depth-stencil) values, e.g. a render target's depth attachment; behaviour-identical to three.js DepthTexture.
// Translated from three.js r187 src/textures/DepthTexture.js

import { TextureSource } from './TextureSource.ts';
import { Texture } from './Texture.ts';
import type { TextureJSON } from './Texture.ts';
import { NearestFilter, UnsignedIntType, DepthFormat, DepthStencilFormat } from '../constants.ts';
import type { DepthTexturePixelFormat, MagnificationTextureFilter, Mapping, MinificationTextureFilter, TextureComparisonFunction, TextureDataType, Wrapping } from '../constants.ts';

export interface DepthTextureImageData {
  width: number | undefined;
  height: number | undefined;
  depth: number;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface DepthTexture<TImage = DepthTextureImageData> {
  flipY: boolean;
  magFilter: MagnificationTextureFilter;
  minFilter: MinificationTextureFilter;
  generateMipmaps: boolean;
  format: DepthTexturePixelFormat;
  type: TextureDataType;
  compareFunction: TextureComparisonFunction | null;
}

export class DepthTexture<TImage = DepthTextureImageData> extends Texture<TImage> {

  declare readonly isDepthTexture: true;

  constructor( width?: number, height?: number, type: TextureDataType = UnsignedIntType, mapping?: Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter: MagnificationTextureFilter = NearestFilter, minFilter: MinificationTextureFilter = NearestFilter, anisotropy?: number, format: DepthTexturePixelFormat = DepthFormat, depth = 1 ) {

    if ( format !== DepthFormat && format !== DepthStencilFormat ) {

      throw new Error( 'THREE.DepthTexture: format must be either THREE.DepthFormat or THREE.DepthStencilFormat' );

    }

    const image = { width: width, height: height, depth: depth };

    super( image as TImage, mapping, wrapS, wrapT, magFilter, minFilter, format, type, anisotropy );

    this.isDepthTexture = true;

    this.flipY = false;
    this.generateMipmaps = false;

    this.compareFunction = null;

  }

  override copy( source: Texture<TImage> ): this {

    super.copy( source );

    this.source = new TextureSource( Object.assign( {}, source.image ) as TImage ); // see #30540
    this.compareFunction = ( source as DepthTexture<TImage> ).compareFunction;

    return this;

  }

  override toJSON( meta?: string | {} ): TextureJSON {

    const data = super.toJSON( meta ) as TextureJSON & { compareFunction: TextureComparisonFunction | null };

    data.compareFunction = this.compareFunction;

    return data;

  }

}
