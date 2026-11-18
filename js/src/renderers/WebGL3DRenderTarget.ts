// Render target with a single 3D texture attachment; behaviour-identical to three.js WebGL3DRenderTarget.
// Translated from three.js r187 src/renderers/WebGL3DRenderTarget.js

import { WebGLRenderTarget } from './WebGLRenderTarget.ts';
import type { RenderTargetOptions } from '../core/RenderTarget.ts';
import { Data3DTexture } from '../textures/Data3DTexture.ts';

export class WebGL3DRenderTarget extends WebGLRenderTarget<Data3DTexture> {

  declare readonly isWebGL3DRenderTarget: true;

  constructor( width = 1, height = 1, depth = 1, options: RenderTargetOptions = {} ) {

    super( width, height, options );

    this.isWebGL3DRenderTarget = true;

    this.depth = depth;

    this.texture = new Data3DTexture( null, width, height, depth );

    this._setTextureOptions!( options );

    this.texture.isRenderTargetTexture = true;

  }

}
