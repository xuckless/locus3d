// Texture over a 2D block of typed-array data; behaviour-identical to three.js DataTexture.
// Translated from three.js r187 src/textures/DataTexture.js

import { NearestFilter } from '../constants.ts';
import type { ColorSpace, MagnificationTextureFilter, Mapping, MinificationTextureFilter, PixelFormat, TextureDataType, Wrapping } from '../constants.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import { Texture } from './Texture.ts';

export interface DataTextureImageData {
  data: TypedArray | null;
  width: number;
  height: number;
}


export class DataTexture extends Texture<DataTextureImageData> {

  declare readonly isDataTexture: true;

  constructor( data: TypedArray | null = null, width = 1, height = 1, format?: PixelFormat, type?: TextureDataType, mapping?: Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter: MagnificationTextureFilter = NearestFilter, minFilter: MinificationTextureFilter = NearestFilter, anisotropy?: number, colorSpace?: ColorSpace ) {

    super( null as never, mapping, wrapS, wrapT, magFilter, minFilter, format, type, anisotropy, colorSpace );

    this.isDataTexture = true;

    this.image = { data: data, width: width, height: height };

    this.generateMipmaps = false;
    this.flipY = false;
    this.unpackAlignment = 1;

  }

}
