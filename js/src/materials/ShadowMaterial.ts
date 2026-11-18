// Transparent material that only receives shadows; behaviour-identical to three.js ShadowMaterial.
// Translated from three.js r187 src/materials/ShadowMaterial.js

import { Color } from '../math/Color.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface ShadowMaterialProperties extends MaterialProperties {
  color: Color;
  fog: boolean;
}

export interface ShadowMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<ShadowMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface ShadowMaterial extends Omit<ShadowMaterialProperties, keyof MaterialProperties> {
  setValues( values?: ShadowMaterialParameters ): void;
}

export class ShadowMaterial extends Material {

  declare readonly isShadowMaterial: boolean;

  constructor( parameters?: ShadowMaterialParameters ) {

    super();

    this.isShadowMaterial = true;

    this.type = 'ShadowMaterial';

    this.color = new Color( 0x000000 );

    this.transparent = true;

    this.fog = true;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.color.copy( source.color );

    this.fog = source.fog;

    return this;

  }

}
