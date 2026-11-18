// Material used by Sprite; behaviour-identical to three.js SpriteMaterial.
// Translated from three.js r187 src/materials/SpriteMaterial.js

import { Color } from '../math/Color.ts';
import type { Texture } from '../textures/Texture.ts';
import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialProperties } from './Material.ts';

export interface SpriteMaterialProperties extends MaterialProperties {
  color: Color;
  map: Texture | null;
  alphaMap: Texture | null;
  rotation: number;
  sizeAttenuation: boolean;
  fog: boolean;
}

export interface SpriteMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<SpriteMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface SpriteMaterial extends Omit<SpriteMaterialProperties, keyof MaterialProperties> {
  setValues( values?: SpriteMaterialParameters ): void;
}

export class SpriteMaterial extends Material {

  declare readonly isSpriteMaterial: boolean;

  constructor( parameters?: SpriteMaterialParameters ) {

    super();

    this.isSpriteMaterial = true;

    this.type = 'SpriteMaterial';

    this.color = new Color( 0xffffff );

    this.map = null;

    this.alphaMap = null;

    this.rotation = 0;

    this.sizeAttenuation = true;

    this.transparent = true;

    this.fog = true;

    this.setValues( parameters );

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.color.copy( source.color );

    this.map = source.map;

    this.alphaMap = source.alphaMap;

    this.rotation = source.rotation;

    this.sizeAttenuation = source.sizeAttenuation;

    this.fog = source.fog;

    return this;

  }

}
