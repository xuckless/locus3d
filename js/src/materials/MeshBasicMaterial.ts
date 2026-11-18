// Unlit material (color, maps, wireframe), unaffected by lights; behaviour-identical to three.js MeshBasicMaterial.
// Translated from three.js r187 src/materials/MeshBasicMaterial.js

import { MultiplyOperation } from '../constants.ts';
import type { Combine } from '../constants.ts';
import { Color } from '../math/Color.ts';
import { Euler } from '../math/Euler.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface MeshBasicMaterialProperties extends MaterialProperties {
  color: Color;
  map: Texture | null;
  lightMap: Texture | null;
  lightMapIntensity: number;
  aoMap: Texture | null;
  aoMapIntensity: number;
  specularMap: Texture | null;
  alphaMap: Texture | null;
  envMap: Texture | null;
  envMapRotation: Euler;
  combine: Combine;
  reflectivity: number;
  refractionRatio: number;
  wireframe: boolean;
  wireframeLinewidth: number;
  wireframeLinecap: 'round' | 'bevel' | 'miter';
  wireframeLinejoin: 'round' | 'bevel' | 'miter';
  fog: boolean;
}

export interface MeshBasicMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MeshBasicMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface MeshBasicMaterial extends Omit<MeshBasicMaterialProperties, keyof MaterialProperties> {
  setValues( values?: MeshBasicMaterialParameters ): void;
}

export class MeshBasicMaterial extends Material {

  declare readonly isMeshBasicMaterial: boolean;

  constructor( parameters?: MeshBasicMaterialParameters ) {

    super();

    this.isMeshBasicMaterial = true;

    this.type = 'MeshBasicMaterial';

    this.color = new Color( 0xffffff ); // diffuse

    this.map = null;

    this.lightMap = null;

    this.lightMapIntensity = 1.0;

    this.aoMap = null;

    this.aoMapIntensity = 1.0;

    this.specularMap = null;

    this.alphaMap = null;

    this.envMap = null;

    this.envMapRotation = new Euler();

    this.combine = MultiplyOperation;

    this.reflectivity = 1;

    this.refractionRatio = 0.98;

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

    this.lightMap = source.lightMap;
    this.lightMapIntensity = source.lightMapIntensity;

    this.aoMap = source.aoMap;
    this.aoMapIntensity = source.aoMapIntensity;

    this.specularMap = source.specularMap;

    this.alphaMap = source.alphaMap;

    this.envMap = source.envMap;
    this.envMapRotation.copy( source.envMapRotation );
    this.combine = source.combine;
    this.reflectivity = source.reflectivity;
    this.refractionRatio = source.refractionRatio;

    this.wireframe = source.wireframe;
    this.wireframeLinewidth = source.wireframeLinewidth;
    this.wireframeLinecap = source.wireframeLinecap;
    this.wireframeLinejoin = source.wireframeLinejoin;

    this.fog = source.fog;

    return this;

  }

}
