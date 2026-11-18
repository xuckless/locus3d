// Material rendering the scene depth, used for shadow maps and depth effects; behaviour-identical to three.js MeshDepthMaterial.
// Translated from three.js r187 src/materials/MeshDepthMaterial.js

import { BasicDepthPacking } from '../constants.ts';
import type { DepthPackingStrategies } from '../constants.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface MeshDepthMaterialProperties extends MaterialProperties {
  depthPacking: DepthPackingStrategies;
  map: Texture | null;
  alphaMap: Texture | null;
  displacementMap: Texture | null;
  displacementScale: number;
  displacementBias: number;
  wireframe: boolean;
  wireframeLinewidth: number;
}

export interface MeshDepthMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MeshDepthMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface MeshDepthMaterial extends Omit<MeshDepthMaterialProperties, keyof MaterialProperties> {
  setValues( values?: MeshDepthMaterialParameters ): void;
}

export class MeshDepthMaterial extends Material {

  declare readonly isMeshDepthMaterial: boolean;

  constructor( parameters?: MeshDepthMaterialParameters ) {

    super();

    this.isMeshDepthMaterial = true;

    this.type = 'MeshDepthMaterial';

    this.depthPacking = BasicDepthPacking;

    this.map = null;

    this.alphaMap = null;

    this.displacementMap = null;

    this.displacementScale = 1;

    this.displacementBias = 0;

    this.wireframe = false;

    this.wireframeLinewidth = 1;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.depthPacking = source.depthPacking;

    this.map = source.map;

    this.alphaMap = source.alphaMap;

    this.displacementMap = source.displacementMap;
    this.displacementScale = source.displacementScale;
    this.displacementBias = source.displacementBias;

    this.wireframe = source.wireframe;
    this.wireframeLinewidth = source.wireframeLinewidth;

    return this;

  }

}
