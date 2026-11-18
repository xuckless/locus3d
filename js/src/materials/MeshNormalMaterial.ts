// Material mapping the normal vector to RGB colors; behaviour-identical to three.js MeshNormalMaterial.
// Translated from three.js r187 src/materials/MeshNormalMaterial.js

import { TangentSpaceNormalMap } from '../constants.ts';
import type { NormalMapTypes } from '../constants.ts';
import { Vector2 } from '../math/Vector2.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface MeshNormalMaterialProperties extends MaterialProperties {
  bumpMap: Texture | null;
  bumpScale: number;
  normalMap: Texture | null;
  normalMapType: NormalMapTypes;
  normalScale: Vector2;
  displacementMap: Texture | null;
  displacementScale: number;
  displacementBias: number;
  wireframe: boolean;
  wireframeLinewidth: number;
  flatShading: boolean;
}

export interface MeshNormalMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MeshNormalMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface MeshNormalMaterial extends Omit<MeshNormalMaterialProperties, keyof MaterialProperties> {
  setValues( values?: MeshNormalMaterialParameters ): void;
}

export class MeshNormalMaterial extends Material {

  declare readonly isMeshNormalMaterial: boolean;

  constructor( parameters?: MeshNormalMaterialParameters ) {

    super();

    this.isMeshNormalMaterial = true;

    this.type = 'MeshNormalMaterial';

    this.bumpMap = null;

    this.bumpScale = 1;

    this.normalMap = null;

    this.normalMapType = TangentSpaceNormalMap;

    this.normalScale = new Vector2( 1, 1 );

    this.displacementMap = null;

    this.displacementScale = 1;

    this.displacementBias = 0;

    this.wireframe = false;

    this.wireframeLinewidth = 1;

    this.flatShading = false;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.bumpMap = source.bumpMap;
    this.bumpScale = source.bumpScale;

    this.normalMap = source.normalMap;
    this.normalMapType = source.normalMapType;
    this.normalScale.copy( source.normalScale );

    this.displacementMap = source.displacementMap;
    this.displacementScale = source.displacementScale;
    this.displacementBias = source.displacementBias;

    this.wireframe = source.wireframe;
    this.wireframeLinewidth = source.wireframeLinewidth;

    this.flatShading = source.flatShading;

    return this;

  }

}
