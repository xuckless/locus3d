// Material for drawing dashed wireframe-style geometries; behaviour-identical to three.js LineDashedMaterial.
// Translated from three.js r187 src/materials/LineDashedMaterial.js

import { LineBasicMaterial } from './LineBasicMaterial.ts';
import type { LineBasicMaterialProperties } from './LineBasicMaterial.ts';
import type { Material, MapColorPropertiesToColorRepresentations } from './Material.ts';

export interface LineDashedMaterialProperties extends LineBasicMaterialProperties {
  scale: number;
  dashSize: number;
  gapSize: number;
}

export interface LineDashedMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<LineDashedMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface LineDashedMaterial extends Omit<LineDashedMaterialProperties, keyof LineBasicMaterialProperties> {
  setValues( values?: LineDashedMaterialParameters ): void;
}

export class LineDashedMaterial extends LineBasicMaterial {

  declare readonly isLineDashedMaterial: boolean;

  constructor( parameters?: LineDashedMaterialParameters ) {

    super();

    this.isLineDashedMaterial = true;
    this.type = 'LineDashedMaterial';

    this.scale = 1;

    this.dashSize = 3;

    this.gapSize = 1;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.scale = source.scale;
    this.dashSize = source.dashSize;
    this.gapSize = source.gapSize;

    return this;

  }

}
