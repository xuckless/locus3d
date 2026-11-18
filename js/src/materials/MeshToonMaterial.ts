// Material implementing toon shading with an optional gradient map; behaviour-identical to three.js MeshToonMaterial.
// Translated from three.js r187 src/materials/MeshToonMaterial.js

import { TangentSpaceNormalMap } from '../constants.ts';
import type { NormalMapTypes } from '../constants.ts';
import { Color } from '../math/Color.ts';
import { Vector2 } from '../math/Vector2.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface MeshToonMaterialProperties extends MaterialProperties {
  color: Color;
  map: Texture | null;
  gradientMap: Texture | null;
  lightMap: Texture | null;
  lightMapIntensity: number;
  aoMap: Texture | null;
  aoMapIntensity: number;
  emissive: Color;
  emissiveIntensity: number;
  emissiveMap: Texture | null;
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
  wireframeLinecap: 'round' | 'bevel' | 'miter';
  wireframeLinejoin: 'round' | 'bevel' | 'miter';
  fog: boolean;
}

export interface MeshToonMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MeshToonMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface MeshToonMaterial extends Omit<MeshToonMaterialProperties, keyof MaterialProperties> {
  setValues( values?: MeshToonMaterialParameters ): void;
}

export class MeshToonMaterial extends Material {

  declare readonly isMeshToonMaterial: boolean;

  constructor( parameters?: MeshToonMaterialParameters ) {

    super();

    this.isMeshToonMaterial = true;

    this.defines = { 'TOON': '' };

    this.type = 'MeshToonMaterial';

    this.color = new Color( 0xffffff );

    this.map = null;

    this.gradientMap = null;

    this.lightMap = null;

    this.lightMapIntensity = 1.0;

    this.aoMap = null;

    this.aoMapIntensity = 1.0;

    this.emissive = new Color( 0x000000 );

    this.emissiveIntensity = 1.0;

    this.emissiveMap = null;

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

    this.wireframeLinecap = 'round';

    this.wireframeLinejoin = 'round';

    this.fog = true;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.color.copy( source.color );

    this.map = source.map;
    this.gradientMap = source.gradientMap;

    this.lightMap = source.lightMap;
    this.lightMapIntensity = source.lightMapIntensity;

    this.aoMap = source.aoMap;
    this.aoMapIntensity = source.aoMapIntensity;

    this.emissive.copy( source.emissive );
    this.emissiveMap = source.emissiveMap;
    this.emissiveIntensity = source.emissiveIntensity;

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
    this.wireframeLinecap = source.wireframeLinecap;
    this.wireframeLinejoin = source.wireframeLinejoin;

    this.fog = source.fog;

    return this;

  }

}
