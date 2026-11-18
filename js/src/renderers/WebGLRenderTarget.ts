// RenderTarget flagged for the WebGL renderer; behaviour-identical to three.js WebGLRenderTarget.
// Translated from three.js r187 src/renderers/WebGLRenderTarget.js

import { RenderTarget } from '../core/RenderTarget.ts';
import type { RenderTargetOptions } from '../core/RenderTarget.ts';
import type { Texture } from '../textures/Texture.ts';

export class WebGLRenderTarget<TTexture extends Texture | Texture[] = Texture> extends RenderTarget<TTexture> {

  declare readonly isWebGLRenderTarget: true;

  constructor( width = 1, height = 1, options: RenderTargetOptions = {} ) {

    super( width, height, options );

    this.isWebGLRenderTarget = true;

  }

}
