// Render target whose attachments are 3D textures; behaviour-identical to three.js RenderTarget3D.
// Translated from three.js r187 src/core/RenderTarget3D.js

import { RenderTarget } from './RenderTarget.ts';
import type { RenderTargetOptions } from './RenderTarget.ts';
import { Data3DTexture } from '../textures/Data3DTexture.ts';

export class RenderTarget3D extends RenderTarget {

  declare readonly isRenderTarget3D: true;

  constructor( width = 1, height = 1, depth = 1, options: RenderTargetOptions = {} ) {

    super( width, height, options );

    this.isRenderTarget3D = true;

    this.depth = depth;

    // overwrite attachments with 3D textures

    for ( let i = 0; i < this.textures.length; i ++ ) {

      const texture = new Data3DTexture( null, width, height, depth );
      texture.isRenderTargetTexture = true;
      texture.renderTarget = this;
      this.textures[ i ] = texture;

    }

    this._setTextureOptions!( options );

  }

}
