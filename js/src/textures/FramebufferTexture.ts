// Texture the renderer fills by copying the current framebuffer into it; behaviour-identical to three.js FramebufferTexture.
// Translated from three.js r187 src/textures/FramebufferTexture.js

import { Texture } from './Texture.ts';
import { TextureSource } from './TextureSource.ts';
import { NearestFilter } from '../constants.ts';

export interface FramebufferTextureImageData {
  width: number;
  height: number;
}


export class FramebufferTexture extends Texture<FramebufferTextureImageData> {

  declare readonly isFramebufferTexture: true;

  constructor( width: number, height: number ) {

    super( { width, height } );

    this.isFramebufferTexture = true;

    this.magFilter = NearestFilter;
    this.minFilter = NearestFilter;

    this.generateMipmaps = false;

    this.needsUpdate = true;

  }

  override copy( source: Texture<FramebufferTextureImageData> ): this {

    super.copy( source );

    // Texture.copy() shares the source; the image is cloned so resizing one framebuffer texture does not affect the other
    this.source = new TextureSource( Object.assign( {}, source.image ) );

    return this;

  }

}
