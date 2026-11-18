// Material for drawing wireframe-style geometries; behaviour-identical to three.js LineBasicMaterial.
// Translated from three.js r187 src/materials/LineBasicMaterial.js

import { Color } from '../math/Color.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface LineBasicMaterialProperties extends MaterialProperties {
  color: Color;
  map: Texture | null;
  linewidth: number;
  linecap: 'butt' | 'round' | 'square';
  linejoin: 'round' | 'bevel' | 'miter';
  fog: boolean;
}

export interface LineBasicMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<LineBasicMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface LineBasicMaterial extends Omit<LineBasicMaterialProperties, keyof MaterialProperties> {
  setValues( values?: LineBasicMaterialParameters ): void;
}

export class LineBasicMaterial extends Material {

  declare readonly isLineBasicMaterial: boolean;

  constructor( parameters?: LineBasicMaterialParameters ) {

    super();

    this.isLineBasicMaterial = true;

    this.type = 'LineBasicMaterial';

    this.color = new Color( 0xffffff );

    this.map = null;

    this.linewidth = 1;

    this.linecap = 'round';

    this.linejoin = 'round';

    this.fog = true;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.color.copy( source.color );

    this.map = source.map;

    this.linewidth = source.linewidth;
    this.linecap = source.linecap;
    this.linejoin = source.linejoin;

    this.fog = source.fog;

    return this;

  }

}
