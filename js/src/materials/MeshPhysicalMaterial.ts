// Physically based material with clearcoat, sheen, transmission, iridescence, anisotropy and dispersion; behaviour-identical to three.js MeshPhysicalMaterial.
// Translated from three.js r187 src/materials/MeshPhysicalMaterial.js

import { Color } from '../math/Color.ts';
import { Vector2 } from '../math/Vector2.ts';
import { clamp } from '../math/MathUtils.ts';
import { warnOnce } from '../utils.ts';
import type { Texture } from '../textures/Texture.ts';
import type { Material, MapColorPropertiesToColorRepresentations } from './Material.ts';
import { MeshStandardMaterial } from './MeshStandardMaterial.ts';
import type { MeshStandardMaterialProperties } from './MeshStandardMaterial.ts';

export interface MeshPhysicalMaterialProperties extends MeshStandardMaterialProperties {
  anisotropyRotation: number;
  anisotropyMap: Texture | null;
  clearcoatMap: Texture | null;
  clearcoatRoughness: number;
  clearcoatRoughnessMap: Texture | null;
  clearcoatNormalScale: Vector2;
  clearcoatNormalMap: Texture | null;
  diffuseRoughnessMap: Texture | null;
  ior: number;
  reflectivity: number;
  iridescenceMap: Texture | null;
  iridescenceIOR: number;
  iridescenceThicknessMinimum: number;
  iridescenceThicknessMaximum: number;
  iridescenceThicknessMap: Texture | null;
  sheenColor: Color;
  sheenColorMap: Texture | null;
  sheenRoughness: number;
  sheenRoughnessMap: Texture | null;
  transmissionMap: Texture | null;
  thickness: number;
  thicknessMap: Texture | null;
  attenuationDistance: number;
  attenuationColor: Color;
  specularIntensity: number;
  specularIntensityMap: Texture | null;
  specularColor: Color;
  specularColorMap: Texture | null;
  anisotropy: number;
  clearcoat: number;
  diffuseRoughness: number;
  iridescence: number;
  dispersion: number;
  retroreflectivity: number;
  sheen: number;
  transmission: number;
  iridescenceThicknessRange: [number, number];
}

export interface MeshPhysicalMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MeshPhysicalMaterialProperties>> {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
// The accessor-backed properties and `reflectivity` (an instance accessor) are declared on the class instead; the `_` storage fields are
// optional so that @types/three's declaration (which omits them) stays assignable to this class.
export interface MeshPhysicalMaterial extends Omit<MeshPhysicalMaterialProperties, keyof MeshStandardMaterialProperties | 'reflectivity' | 'anisotropy' | 'clearcoat' | 'diffuseRoughness' | 'iridescence' | 'dispersion' | 'retroreflectivity' | 'sheen' | 'transmission' | 'iridescenceThicknessRange'> {
  setValues( values?: MeshPhysicalMaterialParameters ): void;
  reflectivity: number;
  _anisotropy?: number;
  _clearcoat?: number;
  _diffuseRoughness?: number;
  _dispersion?: number;
  _iridescence?: number;
  _retroreflectivity?: number;
  _sheen?: number;
  _transmission?: number;
}

/**
 * three defines `reflectivity` per instance with fresh functions; locus3d shares one descriptor (same behaviour and
 * descriptor shape) so every instance keeps one V8 map.
 */
const REFLECTIVITY: PropertyDescriptor = {
  get: function ( this: MeshPhysicalMaterial ) {

    return ( clamp( 2.5 * ( this.ior - 1 ) / ( this.ior + 1 ), 0, 1 ) );

  },
  set: function ( this: MeshPhysicalMaterial, reflectivity: number ) {

    this.ior = ( 1 + 0.4 * reflectivity ) / ( 1 - 0.4 * reflectivity );

  }
};

export class MeshPhysicalMaterial extends MeshStandardMaterial {

  declare readonly isMeshPhysicalMaterial: boolean;

  constructor( parameters?: MeshPhysicalMaterialParameters ) {

    super();

    this.isMeshPhysicalMaterial = true;

    this.defines = {

      'STANDARD': '',
      'PHYSICAL': ''

    };

    this.type = 'MeshPhysicalMaterial';

    this.anisotropyRotation = 0;
    this.anisotropyMap = null;

    this.clearcoatMap = null;
    this.clearcoatRoughness = 0.0;
    this.clearcoatRoughnessMap = null;
    this.clearcoatNormalScale = new Vector2( 1, 1 );
    this.clearcoatNormalMap = null;

    this.diffuseRoughnessMap = null;

    this.ior = 1.5;

    Object.defineProperty( this, 'reflectivity', REFLECTIVITY );

    this.iridescenceMap = null;
    this.iridescenceIOR = 1.3;
    this.iridescenceThicknessMinimum = 100;
    this.iridescenceThicknessMaximum = 400;
    this.iridescenceThicknessMap = null;

    this.sheenColor = new Color( 0x000000 );
    this.sheenColorMap = null;
    this.sheenRoughness = 1.0;
    this.sheenRoughnessMap = null;

    this.transmissionMap = null;

    this.thickness = 0;
    this.thicknessMap = null;
    this.attenuationDistance = Infinity;
    this.attenuationColor = new Color( 1, 1, 1 );

    this.specularIntensity = 1.0;
    this.specularIntensityMap = null;
    this.specularColor = new Color( 1, 1, 1 );
    this.specularColorMap = null;

    this._anisotropy = 0;
    this._clearcoat = 0;
    this._diffuseRoughness = 0;
    this._dispersion = 0;
    this._iridescence = 0;
    this._retroreflectivity = 0;
    this._sheen = 0.0;
    this._transmission = 0;

    this.setValues( parameters );

  }

  get anisotropy(): number {

    return this._anisotropy!;

  }

  set anisotropy( value: number ) {

    if ( this._anisotropy! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._anisotropy = value;

  }

  get clearcoat(): number {

    return this._clearcoat!;

  }

  set clearcoat( value: number ) {

    if ( this._clearcoat! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._clearcoat = value;

  }

  get diffuseRoughness(): number {

    return this._diffuseRoughness!;

  }

  set diffuseRoughness( value: number ) {

    if ( this._diffuseRoughness! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._diffuseRoughness = value;

  }

  get iridescence(): number {

    return this._iridescence!;

  }

  set iridescence( value: number ) {

    if ( this._iridescence! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._iridescence = value;

  }

  get dispersion(): number {

    return this._dispersion!;

  }

  set dispersion( value: number ) {

    if ( this._dispersion! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._dispersion = value;

  }

  get retroreflectivity(): number {

    return this._retroreflectivity!;

  }

  set retroreflectivity( value: number ) {

    if ( this._retroreflectivity! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._retroreflectivity = value;

  }

  get sheen(): number {

    return this._sheen!;

  }

  set sheen( value: number ) {

    if ( this._sheen! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._sheen = value;

  }

  get transmission(): number {

    return this._transmission!;

  }

  set transmission( value: number ) {

    if ( this._transmission! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._transmission = value;

  }

  get iridescenceThicknessRange(): [number, number] {

    warnOnce( 'MeshPhysicalMaterial: The "iridescenceThicknessRange" property has been replaced by "iridescenceThicknessMinimum" and "iridescenceThicknessMaximum".' ); // @deprecated r187

    return [ this.iridescenceThicknessMinimum, this.iridescenceThicknessMaximum ];

  }

  set iridescenceThicknessRange( value: [number, number] ) {

    warnOnce( 'MeshPhysicalMaterial: The "iridescenceThicknessRange" property has been replaced by "iridescenceThicknessMinimum" and "iridescenceThicknessMaximum".' ); // @deprecated r187

    this.iridescenceThicknessMinimum = value[ 0 ];
    this.iridescenceThicknessMaximum = value[ 1 ];

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.defines = {

      'STANDARD': '',
      'PHYSICAL': ''

    };

    this.anisotropy = source.anisotropy;
    this.anisotropyRotation = source.anisotropyRotation;
    this.anisotropyMap = source.anisotropyMap;

    this.clearcoat = source.clearcoat;
    this.clearcoatMap = source.clearcoatMap;
    this.clearcoatRoughness = source.clearcoatRoughness;
    this.clearcoatRoughnessMap = source.clearcoatRoughnessMap;
    this.clearcoatNormalMap = source.clearcoatNormalMap;
    this.clearcoatNormalScale.copy( source.clearcoatNormalScale );

    this.diffuseRoughness = source.diffuseRoughness;
    this.diffuseRoughnessMap = source.diffuseRoughnessMap;

    this.dispersion = source.dispersion;

    this.ior = source.ior;

    this.iridescence = source.iridescence;
    this.iridescenceMap = source.iridescenceMap;
    this.iridescenceIOR = source.iridescenceIOR;
    this.iridescenceThicknessMinimum = source.iridescenceThicknessMinimum;
    this.iridescenceThicknessMaximum = source.iridescenceThicknessMaximum;
    this.iridescenceThicknessMap = source.iridescenceThicknessMap;

    this.retroreflectivity = source.retroreflectivity;

    this.sheen = source.sheen;
    this.sheenColor.copy( source.sheenColor );
    this.sheenColorMap = source.sheenColorMap;
    this.sheenRoughness = source.sheenRoughness;
    this.sheenRoughnessMap = source.sheenRoughnessMap;

    this.transmission = source.transmission;
    this.transmissionMap = source.transmissionMap;

    this.thickness = source.thickness;
    this.thicknessMap = source.thicknessMap;
    this.attenuationDistance = source.attenuationDistance;
    this.attenuationColor.copy( source.attenuationColor );

    this.specularIntensity = source.specularIntensity;
    this.specularIntensityMap = source.specularIntensityMap;
    this.specularColor.copy( source.specularColor );
    this.specularColorMap = source.specularColorMap;

    return this;

  }

}
