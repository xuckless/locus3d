// Texture over an array of 2D layers of typed-array data; behaviour-identical to three.js DataArrayTexture.
// Translated from three.js r187 src/textures/DataArrayTexture.js

import { ClampToEdgeWrapping, NearestFilter } from '../constants.ts';
import type { Wrapping } from '../constants.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import { Texture } from './Texture.ts';

export interface DataArrayTextureImageData {
  data: TypedArray | null;
  width: number;
  height: number;
  depth: number;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
// @types/three declares `wrapR: boolean` here, which contradicts the runtime (a wrapping constant); the runtime type is used.
export interface DataArrayTexture {
  wrapR: Wrapping;
  layerUpdates: Set<number>;
}

export class DataArrayTexture extends Texture<DataArrayTextureImageData> {

  declare readonly isDataArrayTexture: true;

  constructor( data: TypedArray | null = null, width = 1, height = 1, depth = 1 ) {

    super( null as never );

    this.isDataArrayTexture = true;

    this.image = { data, width, height, depth };

    this.magFilter = NearestFilter;
    this.minFilter = NearestFilter;

    this.wrapR = ClampToEdgeWrapping;

    this.generateMipmaps = false;
    this.flipY = false;
    this.unpackAlignment = 1;

    this.layerUpdates = new Set();

  }

  override copy( source: Texture<DataArrayTextureImageData> ): this {

    super.copy( source );

    this.wrapR = ( source as DataArrayTexture ).wrapR;

    return this;

  }

  addLayerUpdate( layerIndex: number ): void {

    this.layerUpdates.add( layerIndex );

  }

  clearLayerUpdates(): void {

    this.layerUpdates.clear();

  }

}
