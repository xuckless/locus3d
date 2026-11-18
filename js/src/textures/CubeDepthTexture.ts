// Depth texture holding the six faces of a cube map (e.g. point-light shadow maps); behaviour-identical to three.js CubeDepthTexture.
// Translated from three.js r187 src/textures/CubeDepthTexture.js

import { DepthTexture } from './DepthTexture.ts';
import type { DepthTextureImageData } from './DepthTexture.ts';
import { CubeReflectionMapping, NearestFilter, UnsignedIntType, DepthFormat } from '../constants.ts';
import type { DepthTexturePixelFormat, MagnificationTextureFilter, Mapping, MinificationTextureFilter, TextureDataType, Wrapping } from '../constants.ts';

export type CubeDepthTextureImageData = [
  DepthTextureImageData,
  DepthTextureImageData,
  DepthTextureImageData,
  DepthTextureImageData,
  DepthTextureImageData,
  DepthTextureImageData,
];


export class CubeDepthTexture extends DepthTexture<CubeDepthTextureImageData> {

  declare readonly isCubeDepthTexture: true;
  declare readonly isCubeTexture: true;

  constructor( size: number, type: TextureDataType = UnsignedIntType, mapping: Mapping = CubeReflectionMapping as unknown as Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter: MagnificationTextureFilter = NearestFilter, minFilter: MinificationTextureFilter = NearestFilter, anisotropy?: number, format: DepthTexturePixelFormat = DepthFormat ) {

    // Create 6 identical image descriptors for the cube faces
    const image = { width: size, height: size, depth: 1 };
    const images: CubeDepthTextureImageData = [ image, image, image, image, image, image ];

    // Call DepthTexture constructor with width, height
    super( size, size, type, mapping, wrapS, wrapT, magFilter, minFilter, anisotropy, format );

    // Replace the single image with the array of 6 images
    this.image = images;

    this.isCubeDepthTexture = true;
    this.isCubeTexture = true;

  }

  get images(): CubeDepthTextureImageData {

    return this.image;

  }

  set images( value: CubeDepthTextureImageData ) {

    this.image = value;

  }

}
