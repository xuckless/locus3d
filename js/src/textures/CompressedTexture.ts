// Texture holding precompressed mipmaps (DXT, ETC, ASTC, ...); behaviour-identical to three.js CompressedTexture.
// Translated from three.js r187 src/textures/CompressedTexture.js

import type { CompressedPixelFormat, MagnificationTextureFilter, Mapping, MinificationTextureFilter, TextureDataType, Wrapping } from '../constants.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import { Texture } from './Texture.ts';

export interface CompressedTextureMipmap {
  data: TypedArray;
  width: number;
  height: number;
}

export interface CompressedTextureImageData {
  width: number;
  height: number;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface CompressedTexture<TImageData = CompressedTextureImageData> {
  mipmaps: CompressedTextureMipmap[];
  format: CompressedPixelFormat;
  flipY: boolean;
  generateMipmaps: boolean;
}

export class CompressedTexture<TImageData = CompressedTextureImageData> extends Texture<TImageData> {

  declare readonly isCompressedTexture: true;

  constructor( mipmaps: CompressedTextureMipmap[] = [], width: number, height: number, format?: CompressedPixelFormat, type?: TextureDataType, mapping?: Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter?: MagnificationTextureFilter, minFilter?: MinificationTextureFilter, anisotropy?: number, colorSpace?: string ) {

    super( null as TImageData, mapping, wrapS, wrapT, magFilter, minFilter, format as never, type, anisotropy, colorSpace as never );

    this.isCompressedTexture = true;

    this.image = { width: width, height: height } as TImageData;

    this.mipmaps = mipmaps;

    // No flipping for compressed textures, see https://github.com/mrdoob/three.js/issues/25200

    this.flipY = false;

    // can't generate mipmaps for compressed textures
    // mips must be embedded in DDS files

    this.generateMipmaps = false;

  }

}
