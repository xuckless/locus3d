// Render target with a single array texture attachment; behaviour-identical to three.js WebGLArrayRenderTarget.
// Translated from three.js r187 src/renderers/WebGLArrayRenderTarget.js

import { WebGLRenderTarget } from './WebGLRenderTarget.ts';
import type { RenderTargetOptions } from '../core/RenderTarget.ts';
import { DataArrayTexture } from '../textures/DataArrayTexture.ts';

export class WebGLArrayRenderTarget extends WebGLRenderTarget<DataArrayTexture> {

  declare readonly isWebGLArrayRenderTarget: true;

  constructor( width = 1, height = 1, depth = 1, options: RenderTargetOptions = {} ) {

    super( width, height, options );

    this.isWebGLArrayRenderTarget = true;

    this.depth = depth;

    this.texture = new DataArrayTexture( null, width, height, depth );

    this._setTextureOptions!( options );

    this.texture.isRenderTargetTexture = true;

  }

}
