// Compressed texture with a layer per mipmap set (texture array); behaviour-identical to three.js CompressedArrayTexture.
// Translated from three.js r187 src/textures/CompressedArrayTexture.js

import { ClampToEdgeWrapping } from '../constants.ts';
import type { CompressedPixelFormat, TextureDataType, Wrapping } from '../constants.ts';
import { CompressedTexture } from './CompressedTexture.ts';
import type { CompressedTextureImageData, CompressedTextureMipmap } from './CompressedTexture.ts';
import type { Texture } from './Texture.ts';

export interface CompressedArrayTextureImageData extends CompressedTextureImageData {
  depth: number;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface CompressedArrayTexture {
  wrapR: Wrapping;
  layerUpdates: Set<number>;
}

export class CompressedArrayTexture extends CompressedTexture<CompressedArrayTextureImageData> {

  declare readonly isCompressedArrayTexture: true;

  constructor( mipmaps: CompressedTextureMipmap[], width: number, height: number, depth: number, format: CompressedPixelFormat, type?: TextureDataType ) {

    super( mipmaps, width, height, format, type );

    this.isCompressedArrayTexture = true;
    this.image.depth = depth;
    this.wrapR = ClampToEdgeWrapping;

    this.layerUpdates = new Set();

  }

  override copy( source: Texture<CompressedArrayTextureImageData> ): this {

    super.copy( source );

    this.wrapR = ( source as CompressedArrayTexture ).wrapR;

    return this;

  }

  addLayerUpdate( layerIndex: number ): void {

    this.layerUpdates.add( layerIndex );

  }

  clearLayerUpdates(): void {

    this.layerUpdates.clear();

  }

}
