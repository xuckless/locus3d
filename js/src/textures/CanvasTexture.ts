// Texture whose image is an HTML canvas, flagged for upload on creation; behaviour-identical to three.js CanvasTexture.
// Translated from three.js r187 src/textures/CanvasTexture.js

import type { MagnificationTextureFilter, Mapping, MinificationTextureFilter, PixelFormat, TextureDataType, Wrapping } from '../constants.ts';
import { Texture } from './Texture.ts';


export class CanvasTexture<TCanvas = HTMLCanvasElement> extends Texture<TCanvas> {

  declare readonly isCanvasTexture: true;

  constructor( canvas?: TCanvas, mapping?: Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter?: MagnificationTextureFilter, minFilter?: MinificationTextureFilter, format?: PixelFormat, type?: TextureDataType, anisotropy?: number ) {

    super( canvas, mapping, wrapS, wrapT, magFilter, minFilter, format, type, anisotropy );

    this.isCanvasTexture = true;

    this.needsUpdate = true;

  }

}
