// Texture holding the six faces of a cube map; behaviour-identical to three.js CubeTexture.
// Translated from three.js r187 src/textures/CubeTexture.js

import { CubeReflectionMapping } from '../constants.ts';
import type { CubeTextureMapping, MagnificationTextureFilter, Mapping, MinificationTextureFilter, PixelFormat, TextureDataType, Wrapping } from '../constants.ts';
import { Texture } from './Texture.ts';

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface CubeTexture<TImage = unknown> {
  mapping: CubeTextureMapping;
  flipY: boolean;
}

export class CubeTexture<TImage = unknown> extends Texture<TImage[]> {

  declare readonly isCubeTexture: true;

  constructor( images: TImage[] = [], mapping: CubeTextureMapping = CubeReflectionMapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter?: MagnificationTextureFilter, minFilter?: MinificationTextureFilter, format?: PixelFormat, type?: TextureDataType, anisotropy?: number, colorSpace?: string ) {

    super( images, mapping as unknown as Mapping, wrapS, wrapT, magFilter, minFilter, format, type, anisotropy, colorSpace as never );

    this.isCubeTexture = true;

    this.flipY = false;

  }

  get images(): TImage[] {

    return this.image;

  }

  set images( value: TImage[] ) {

    this.image = value;

  }

}
