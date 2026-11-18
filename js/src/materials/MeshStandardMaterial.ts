// Physically based (metallic-roughness) material; behaviour-identical to three.js MeshStandardMaterial.
// Translated from three.js r187 src/materials/MeshStandardMaterial.js

import { TangentSpaceNormalMap } from '../constants.ts';
import type { NormalMapTypes } from '../constants.ts';
import { Color } from '../math/Color.ts';
import { Euler } from '../math/Euler.ts';
import { Vector2 } from '../math/Vector2.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface MeshStandardMaterialProperties extends MaterialProperties {
  color: Color;
  roughness: number;
  metalness: number;
  map: Texture | null;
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
  roughnessMap: Texture | null;
  metalnessMap: Texture | null;
  alphaMap: Texture | null;
  envMap: Texture | null;
  envMapRotation: Euler;
  envMapIntensity: number;
  wireframe: boolean;
  wireframeLinewidth: number;
  wireframeLinecap: 'round' | 'bevel' | 'miter';
  wireframeLinejoin: 'round' | 'bevel' | 'miter';
  flatShading: boolean;
  fog: boolean;
}

export interface MeshStandardMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MeshStandardMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface MeshStandardMaterial extends Omit<MeshStandardMaterialProperties, keyof MaterialProperties> {
  setValues( values?: MeshStandardMaterialParameters ): void;
}

export class MeshStandardMaterial extends Material {

  declare readonly isMeshStandardMaterial: boolean;

  constructor( parameters?: MeshStandardMaterialParameters ) {

    super();

    this.isMeshStandardMaterial = true;

    this.type = 'MeshStandardMaterial';

    this.defines = { 'STANDARD': '' };

    this.color = new Color( 0xffffff ); // diffuse

    this.roughness = 1.0;

    this.metalness = 0.0;

    this.map = null;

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

    this.roughnessMap = null;

    this.metalnessMap = null;

    this.alphaMap = null;

    this.envMap = null;

    this.envMapRotation = new Euler();

    this.envMapIntensity = 1.0;

    this.wireframe = false;

    this.wireframeLinewidth = 1;

    this.wireframeLinecap = 'round';

    this.wireframeLinejoin = 'round';

    this.flatShading = false;

    this.fog = true;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.defines = { 'STANDARD': '' };

    this.color.copy( source.color );
    this.roughness = source.roughness;
    this.metalness = source.metalness;

    this.map = source.map;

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

    this.roughnessMap = source.roughnessMap;

    this.metalnessMap = source.metalnessMap;

    this.alphaMap = source.alphaMap;

    this.envMap = source.envMap;
    this.envMapRotation.copy( source.envMapRotation );
    this.envMapIntensity = source.envMapIntensity;

    this.wireframe = source.wireframe;
    this.wireframeLinewidth = source.wireframeLinewidth;
    this.wireframeLinecap = source.wireframeLinecap;
    this.wireframeLinejoin = source.wireframeLinejoin;

    this.flatShading = source.flatShading;

    this.fog = source.fog;

    return this;

  }

}
