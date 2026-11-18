// Material rendering the distance to a point light, used for point light shadow maps; behaviour-identical to three.js MeshDistanceMaterial.
// Translated from three.js r187 src/materials/MeshDistanceMaterial.js

import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface MeshDistanceMaterialProperties extends MaterialProperties {
  map: Texture | null;
  alphaMap: Texture | null;
  displacementMap: Texture | null;
  displacementScale: number;
  displacementBias: number;
}

export interface MeshDistanceMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MeshDistanceMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface MeshDistanceMaterial extends Omit<MeshDistanceMaterialProperties, keyof MaterialProperties> {
  setValues( values?: MeshDistanceMaterialParameters ): void;
}

export class MeshDistanceMaterial extends Material {

  declare readonly isMeshDistanceMaterial: boolean;

  constructor( parameters?: MeshDistanceMaterialParameters ) {

    super();

    this.isMeshDistanceMaterial = true;

    this.type = 'MeshDistanceMaterial';

    this.map = null;

    this.alphaMap = null;

    this.displacementMap = null;

    this.displacementScale = 1;

    this.displacementBias = 0;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.map = source.map;

    this.alphaMap = source.alphaMap;

    this.displacementMap = source.displacementMap;
    this.displacementScale = source.displacementScale;
    this.displacementBias = source.displacementBias;

    return this;

  }

}
