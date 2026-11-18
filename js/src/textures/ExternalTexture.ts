// Texture wrapping a GPU texture created outside the engine (e.g. by WebXR); behaviour-identical to three.js ExternalTexture.
// Translated from three.js r187 src/textures/ExternalTexture.js

import { Texture } from './Texture.ts';
import type { GPUTextureLike } from './TexturesInterfaces.ts';

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface ExternalTexture {
  sourceTexture: WebGLTexture | GPUTextureLike | null;
}

export class ExternalTexture extends Texture<null> {

  declare readonly isExternalTexture: true;

  constructor( sourceTexture: WebGLTexture | GPUTextureLike | null = null ) {

    super();

    this.sourceTexture = sourceTexture;

    this.isExternalTexture = true;

  }

  override copy( source: Texture<null> ): this {

    super.copy( source );

    this.sourceTexture = ( source as ExternalTexture ).sourceTexture;

    return this;

  }

}
