// Compressed texture holding the six faces of a cube map; behaviour-identical to three.js CompressedCubeTexture.
// Translated from three.js r187 src/textures/CompressedCubeTexture.js

import { CubeReflectionMapping } from '../constants.ts';
import type { CompressedPixelFormat, Mapping, TextureDataType } from '../constants.ts';
import { CompressedTexture } from './CompressedTexture.ts';
import type { CompressedTextureImageData } from './CompressedTexture.ts';


export class CompressedCubeTexture extends CompressedTexture<CompressedTextureImageData[]> {

  declare readonly isCompressedCubeTexture: true;
  declare readonly isCubeTexture: true;

  constructor( images: CompressedTextureImageData[], format?: CompressedPixelFormat, type?: TextureDataType ) {

    // the cube mapping is not part of @types/three's `Mapping` for this parameter, but is what three passes
    super( undefined, images[ 0 ]!.width, images[ 0 ]!.height, format, type, CubeReflectionMapping as unknown as Mapping );

    this.isCompressedCubeTexture = true;
    this.isCubeTexture = true;

    this.image = images;

  }

}
