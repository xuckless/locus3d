// Texture over a 3D block of typed-array data; behaviour-identical to three.js Data3DTexture.
// Translated from three.js r187 src/textures/Data3DTexture.js

import { ClampToEdgeWrapping, NearestFilter } from '../constants.ts';
import type { Wrapping } from '../constants.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import { Texture } from './Texture.ts';

export interface Data3DTextureImageData {
  data: TypedArray | null;
  width: number;
  height: number;
  depth: number;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Data3DTexture {
  wrapR: Wrapping;
}

export class Data3DTexture extends Texture<Data3DTextureImageData> {

  declare readonly isData3DTexture: true;

  constructor( data: TypedArray | null = null, width = 1, height = 1, depth = 1 ) {

    // We're going to add .setXXX() methods for setting properties later.
    // Users can still set in Data3DTexture directly.
    //
    //	const texture = new THREE.Data3DTexture( data, width, height, depth );
    // 	texture.anisotropy = 16;
    //
    // See #14839

    super( null as never );

    this.isData3DTexture = true;

    this.image = { data, width, height, depth };

    this.magFilter = NearestFilter;
    this.minFilter = NearestFilter;

    this.wrapR = ClampToEdgeWrapping;

    this.generateMipmaps = false;
    this.flipY = false;
    this.unpackAlignment = 1;

  }

  override copy( source: Texture<Data3DTextureImageData> ): this {

    super.copy( source );

    this.wrapR = ( source as Data3DTexture ).wrapR;

    return this;

  }

}
