// Loads a JSON file (or parses a JSON object) of a material; behaviour-identical to three.js MaterialLoader.
// Translated from three.js r187 src/loaders/MaterialLoader.js

import { FileLoader } from './FileLoader.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import { ShadowMaterial } from '../materials/ShadowMaterial.ts';
import { SpriteMaterial } from '../materials/SpriteMaterial.ts';
import { RawShaderMaterial } from '../materials/RawShaderMaterial.ts';
import { ShaderMaterial } from '../materials/ShaderMaterial.ts';
import { PointsMaterial } from '../materials/PointsMaterial.ts';
import { MeshPhysicalMaterial } from '../materials/MeshPhysicalMaterial.ts';
import { MeshStandardMaterial } from '../materials/MeshStandardMaterial.ts';
import { MeshPhongMaterial } from '../materials/MeshPhongMaterial.ts';
import { MeshToonMaterial } from '../materials/MeshToonMaterial.ts';
import { MeshNormalMaterial } from '../materials/MeshNormalMaterial.ts';
import { MeshLambertMaterial } from '../materials/MeshLambertMaterial.ts';
import { MeshDepthMaterial } from '../materials/MeshDepthMaterial.ts';
import { MeshDistanceMaterial } from '../materials/MeshDistanceMaterial.ts';
import { MeshBasicMaterial } from '../materials/MeshBasicMaterial.ts';
import { MeshMatcapMaterial } from '../materials/MeshMatcapMaterial.ts';
import { LineDashedMaterial } from '../materials/LineDashedMaterial.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import { Material } from '../materials/Material.ts';
import type { MaterialJSON } from '../materials/Material.ts';
import type { Texture } from '../textures/Texture.ts';
import { error, warnOnce } from '../utils.ts';

const _customMaterials: Record<string, new () => Material> = {};

export class MaterialLoader extends Loader<Material> {

  /** The textures (by uuid) the parsed materials refer to. */
  declare textures: { [ key: string ]: Texture };

  constructor( manager?: LoadingManager ) {

    super( manager );

    this.textures = {};

  }

  override load( url: string, onLoad: ( data: Material ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): void {

    const scope = this;

    const loader = new FileLoader<string>( scope.manager );
    loader.setPriority( scope.priority );
    loader.setCache( scope.cache );
    loader.setPath( scope.path );
    loader.setRequestHeader( scope.requestHeader );
    loader.setWithCredentials( scope.withCredentials );
    loader.load( url, function ( text ) {

      try {

        onLoad( scope.parse( JSON.parse( text ) ) );

      } catch ( e ) {

        if ( onError ) {

          onError( e );

        } else {

          error( e );

        }

        scope.manager.itemError( url );

      }

    }, onProgress, onError );

  }

  /** Parses a material JSON object (what `Material.toJSON` produces). */
  override parse( json: unknown ): Material {

    const data = json as MaterialJSON;

    const material = this.createMaterialFromType( data.type );
    material.fromJSON( data, this.textures );

    return material;

  }

  /** Sets the textures the parsed materials look their texture uuids up in. */
  setTextures( value: { [ key: string ]: Texture } ): this {

    this.textures = value;
    return this;

  }

  /** Creates a material of the given type name (a custom type registered with `registerMaterial` included). */
  createMaterialFromType( type: string ): Material {

    return MaterialLoader.createMaterialFromType( type );

  }

  static createMaterialFromType( type: string ): Material {

    const materialLib: Record<string, new () => Material> = {
      ShadowMaterial,
      SpriteMaterial,
      RawShaderMaterial,
      ShaderMaterial,
      PointsMaterial,
      MeshPhysicalMaterial,
      MeshStandardMaterial,
      MeshPhongMaterial,
      MeshToonMaterial,
      MeshNormalMaterial,
      MeshLambertMaterial,
      MeshDepthMaterial,
      MeshDistanceMaterial,
      MeshBasicMaterial,
      MeshMatcapMaterial,
      LineDashedMaterial,
      LineBasicMaterial,
      Material,
      ... _customMaterials,
    };

    const MaterialType = materialLib[ type ];

    let materialInstance: Material;

    if ( MaterialType === undefined ) {

      warnOnce( `MaterialLoader: Unknown material type "${ type }". Use .registerMaterial() before starting the deserialization process.` );

      materialInstance = new Material();

    } else {

      materialInstance = new MaterialType();

    }

    return materialInstance;

  }

  /** Registers a material class for a type name, so `createMaterialFromType` (and ObjectLoader) can restore it. */
  static registerMaterial( type: string, materialClass: new () => Material ): void {

    _customMaterials[ type ] = materialClass;

  }

}
