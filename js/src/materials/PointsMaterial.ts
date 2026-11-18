// Default material used by Points; behaviour-identical to three.js PointsMaterial.
// Translated from three.js r187 src/materials/PointsMaterial.js

import { Color } from '../math/Color.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface PointsMaterialProperties extends MaterialProperties {
  color: Color;
  map: Texture | null;
  alphaMap: Texture | null;
  size: number;
  sizeAttenuation: boolean;
  fog: boolean;
}

export interface PointsMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<PointsMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface PointsMaterial extends Omit<PointsMaterialProperties, keyof MaterialProperties> {
  setValues( values?: PointsMaterialParameters ): void;
}

export class PointsMaterial extends Material {

  declare readonly isPointsMaterial: boolean;

  constructor( parameters?: PointsMaterialParameters ) {

    super();

    this.isPointsMaterial = true;

    this.type = 'PointsMaterial';

    this.color = new Color( 0xffffff );

    this.map = null;

    this.alphaMap = null;

    this.size = 1;

    this.sizeAttenuation = true;

    this.fog = true;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.color.copy( source.color );

    this.map = source.map;

    this.alphaMap = source.alphaMap;

    this.size = source.size;
    this.sizeAttenuation = source.sizeAttenuation;

    this.fog = source.fog;

    return this;

  }

}
