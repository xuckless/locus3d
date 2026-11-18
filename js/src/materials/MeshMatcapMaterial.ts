// Material shaded by sampling a matcap texture with the view-space normal; behaviour-identical to three.js MeshMatcapMaterial.
// Translated from three.js r187 src/materials/MeshMatcapMaterial.js

import { TangentSpaceNormalMap } from '../constants.ts';
import type { NormalMapTypes } from '../constants.ts';
import { Color } from '../math/Color.ts';
import { Vector2 } from '../math/Vector2.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface MeshMatcapMaterialProperties extends MaterialProperties {
  color: Color;
  matcap: Texture | null;
  map: Texture | null;
  bumpMap: Texture | null;
  bumpScale: number;
  normalMap: Texture | null;
  normalMapType: NormalMapTypes;
  normalScale: Vector2;
  displacementMap: Texture | null;
  displacementScale: number;
  displacementBias: number;
  alphaMap: Texture | null;
  wireframe: boolean;
  wireframeLinewidth: number;
  flatShading: boolean;
  fog: boolean;
}

export interface MeshMatcapMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MeshMatcapMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface MeshMatcapMaterial extends Omit<MeshMatcapMaterialProperties, keyof MaterialProperties> {
  setValues( values?: MeshMatcapMaterialParameters ): void;
}

export class MeshMatcapMaterial extends Material {

  declare readonly isMeshMatcapMaterial: boolean;

  constructor( parameters?: MeshMatcapMaterialParameters ) {

    super();

    this.isMeshMatcapMaterial = true;

    this.defines = { 'MATCAP': '' };

    this.type = 'MeshMatcapMaterial';

    this.color = new Color( 0xffffff ); // diffuse

    this.matcap = null;

    this.map = null;

    this.bumpMap = null;

    this.bumpScale = 1;

    this.normalMap = null;

    this.normalMapType = TangentSpaceNormalMap;

    this.normalScale = new Vector2( 1, 1 );

    this.displacementMap = null;

    this.displacementScale = 1;

    this.displacementBias = 0;

    this.alphaMap = null;

    this.wireframe = false;

    this.wireframeLinewidth = 1;

    this.flatShading = false;

    this.fog = true;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.defines = { 'MATCAP': '' };

    this.color.copy( source.color );

    this.matcap = source.matcap;

    this.map = source.map;

    this.bumpMap = source.bumpMap;
    this.bumpScale = source.bumpScale;

    this.normalMap = source.normalMap;
    this.normalMapType = source.normalMapType;
    this.normalScale.copy( source.normalScale );

    this.displacementMap = source.displacementMap;
    this.displacementScale = source.displacementScale;
    this.displacementBias = source.displacementBias;

    this.alphaMap = source.alphaMap;

    this.wireframe = source.wireframe;
    this.wireframeLinewidth = source.wireframeLinewidth;

    this.flatShading = source.flatShading;

    this.fog = source.fog;

    return this;

  }

}
