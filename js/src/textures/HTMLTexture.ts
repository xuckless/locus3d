// Texture rendered from an HTML element (experimental HTML-in-canvas paint API); behaviour-identical to three.js HTMLTexture.
// Translated from three.js r187 src/textures/HTMLTexture.js

import type { MagnificationTextureFilter, Mapping, MinificationTextureFilter, PixelFormat, TextureDataType, Wrapping } from '../constants.ts';
import { Texture } from './Texture.ts';
import type { PaintableParentLike } from './TexturesInterfaces.ts';

export class HTMLTexture extends Texture<HTMLElement> {

  // `boolean` (not the literal `true`) to match @types/three.
  declare readonly isHTMLTexture: boolean;

  constructor( element?: HTMLElement, mapping?: Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter?: MagnificationTextureFilter, minFilter?: MinificationTextureFilter, format?: PixelFormat, type?: TextureDataType, anisotropy?: number ) {

    super( element as HTMLElement, mapping, wrapS, wrapT, magFilter, minFilter, format, type, anisotropy );

    this.isHTMLTexture = true;

    this.generateMipmaps = false;

    this.needsUpdate = true;

    // Repaint on layout changes where the browser supports the experimental paint API.

    const parent = element ? element.parentNode : null;

    if ( parent !== null && 'requestPaint' in parent ) {

      ( parent as PaintableParentLike ).onpaint = () => {

        this.needsUpdate = true;

      };

      ( parent as PaintableParentLike ).requestPaint!();

    }

  }

  override dispose(): void {

    const parent = this.image ? this.image.parentNode : null;

    if ( parent !== null && 'onpaint' in parent ) {

      ( parent as PaintableParentLike ).onpaint = null;

    }

    super.dispose();

  }

}
