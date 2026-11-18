// Material rendered with custom GLSL shaders and uniforms; behaviour-identical to three.js ShaderMaterial.
// Translated from three.js r187 src/materials/ShaderMaterial.js

import { Material } from './Material.ts';
import type { MapColorPropertiesToColorRepresentations, MaterialJSON, MaterialProperties } from './Material.ts';
import { cloneUniforms, cloneUniformsGroups } from '../renderers/shaders/UniformsUtils.ts';
import type { IUniform } from '../renderers/shaders/ShadersInterfaces.ts';
import type { GLSLVersion } from '../constants.ts';
import type { UniformsGroup } from '../core/UniformsGroup.ts';
import { Color } from '../math/Color.ts';
import { Vector2 } from '../math/Vector2.ts';
import type { Vector2Tuple } from '../math/Vector2.ts';
import { Vector3 } from '../math/Vector3.ts';
import type { Vector3Tuple } from '../math/Vector3.ts';
import { Vector4 } from '../math/Vector4.ts';
import type { Vector4Tuple } from '../math/Vector4.ts';
import { Matrix3 } from '../math/Matrix3.ts';
import type { Matrix3Tuple } from '../math/Matrix3.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import type { Matrix4Tuple } from '../math/Matrix4.ts';
import type { Texture } from '../textures/Texture.ts';
import type { TextureSerializationMeta } from '../textures/TexturesInterfaces.ts';

import default_vertex from '../renderers/shaders/ShaderChunk/default_vertex.glsl.ts';
import default_fragment from '../renderers/shaders/ShaderChunk/default_fragment.glsl.ts';

export interface ShaderMaterialProperties extends MaterialProperties {
  defines: Record<string, unknown>;
  uniforms: { [uniform: string]: IUniform };
  uniformsGroups: Array<UniformsGroup>;
  vertexShader: string;
  fragmentShader: string;
  linewidth: number;
  wireframe: boolean;
  wireframeLinewidth: number;
  fog: boolean;
  lights: boolean;
  clipping: boolean;
  extensions: {
    clipCullDistance: boolean;
    multiDraw: boolean;
  };
  defaultAttributeValues: {
    color: [number, number, number];
    uv: [number, number];
    uv1: [number, number];
  };
  index0AttributeName: string | undefined;
  uniformsNeedUpdate: boolean;
  glslVersion: GLSLVersion | null;
}

export interface ShaderMaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<ShaderMaterialProperties>> {}

export type ShaderMaterialUniformJSON =
  | { type: 't'; value: string }
  | { type: 'c'; value: number }
  | { type: 'v2'; value: Vector2Tuple }
  | { type: 'v3'; value: Vector3Tuple }
  | { type: 'v4'; value: Vector4Tuple }
  | { type: 'm3'; value: Matrix3Tuple }
  | { type: 'm4'; value: Matrix4Tuple }
  | { value: unknown };

export interface ShaderMaterialJSON extends MaterialJSON {
  glslVersion: number | null;
  uniforms: Record<string, ShaderMaterialUniformJSON>;
  defines?: Record<string, unknown>;
  vertexShader: string;
  fragmentShader: string;
  lights: boolean;
  clipping: boolean;
  extensions?: Record<string, boolean>;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface ShaderMaterial extends Omit<ShaderMaterialProperties, keyof MaterialProperties> {
  defines: Record<string, unknown>;
  setValues( values?: ShaderMaterialParameters ): void;
}

export class ShaderMaterial extends Material {

  declare readonly isShaderMaterial: boolean;

  constructor( parameters?: ShaderMaterialParameters ) {

    super();

    this.isShaderMaterial = true;

    this.type = 'ShaderMaterial';

    this.defines = {};
    this.uniforms = {};
    this.uniformsGroups = [];

    this.vertexShader = default_vertex;
    this.fragmentShader = default_fragment;

    this.linewidth = 1;

    this.wireframe = false;
    this.wireframeLinewidth = 1;

    this.fog = false; // set to use scene fog
    this.lights = false; // set to use scene lights
    this.clipping = false; // set to use user-defined clipping planes

    this.forceSinglePass = true;

    this.extensions = {
      clipCullDistance: false, // set to use vertex shader clipping
      multiDraw: false // set to use vertex shader multi_draw / enable gl_DrawID
    };

    // When rendered geometry doesn't include these attributes but the material does,
    // use these default values in WebGL. This avoids errors when buffer data is missing.
    this.defaultAttributeValues = {
      'color': [ 1, 1, 1 ],
      'uv': [ 0, 0 ],
      'uv1': [ 0, 0 ]
    };

    this.index0AttributeName = undefined;
    this.uniformsNeedUpdate = false;

    this.glslVersion = null;

    if ( parameters !== undefined ) {

      this.setValues( parameters );

    }

  }

  override copy( source: Material ): this;
  override copy( source: any ): this {

    super.copy( source );

    this.fragmentShader = source.fragmentShader;
    this.vertexShader = source.vertexShader;

    this.uniforms = cloneUniforms( source.uniforms );
    this.uniformsGroups = cloneUniformsGroups( source.uniformsGroups );

    this.defines = Object.assign( {}, source.defines );

    this.wireframe = source.wireframe;
    this.wireframeLinewidth = source.wireframeLinewidth;

    this.fog = source.fog;

    this.lights = source.lights;
    this.clipping = source.clipping;

    this.extensions = Object.assign( {}, source.extensions );

    this.glslVersion = source.glslVersion;

    this.defaultAttributeValues = Object.assign( {}, source.defaultAttributeValues );

    this.index0AttributeName = source.index0AttributeName;
    this.uniformsNeedUpdate = source.uniformsNeedUpdate;

    return this;

  }

  override toJSON( meta?: TextureSerializationMeta | string ): ShaderMaterialJSON {

    const data: Record<string, any> = super.toJSON( meta );

    data.glslVersion = this.glslVersion;
    data.uniforms = {};

    for ( const name in this.uniforms ) {

      const uniform = this.uniforms[ name ]!;
      const value = uniform.value;

      if ( value && value.isTexture ) {

        data.uniforms[ name ] = {
          type: 't',
          value: value.toJSON( meta ).uuid
        };

      } else if ( value && value.isColor ) {

        data.uniforms[ name ] = {
          type: 'c',
          value: value.getHex()
        };

      } else if ( value && value.isVector2 ) {

        data.uniforms[ name ] = {
          type: 'v2',
          value: value.toArray()
        };

      } else if ( value && value.isVector3 ) {

        data.uniforms[ name ] = {
          type: 'v3',
          value: value.toArray()
        };

      } else if ( value && value.isVector4 ) {

        data.uniforms[ name ] = {
          type: 'v4',
          value: value.toArray()
        };

      } else if ( value && value.isMatrix3 ) {

        data.uniforms[ name ] = {
          type: 'm3',
          value: value.toArray()
        };

      } else if ( value && value.isMatrix4 ) {

        data.uniforms[ name ] = {
          type: 'm4',
          value: value.toArray()
        };

      } else {

        data.uniforms[ name ] = {
          value: value
        };

        // note: the array variants v2v, v3v, v4v, m4v and tv are not supported so far

      }

    }

    if ( Object.keys( this.defines ).length > 0 ) data.defines = this.defines;

    data.vertexShader = this.vertexShader;
    data.fragmentShader = this.fragmentShader;
    data.lights = this.lights;
    data.clipping = this.clipping;

    const extensions: Record<string, boolean> = {};

    for ( const key in this.extensions ) {

      if ( ( this.extensions as Record<string, boolean> )[ key ] === true ) extensions[ key ] = true;

    }

    if ( Object.keys( extensions ).length > 0 ) data.extensions = extensions;

    return data as ShaderMaterialJSON;

  }

  override fromJSON( json: MaterialJSON, textures: Record<string, Texture> ): this;
  override fromJSON( this: any, json: any, textures: Record<string, Texture> ): any {

    super.fromJSON( json, textures );

    if ( json.uniforms !== undefined ) {

      for ( const name in json.uniforms ) {

        const uniform = json.uniforms[ name ];

        this.uniforms[ name ] = {};

        switch ( uniform.type ) {

          case 't':
            this.uniforms[ name ].value = textures[ uniform.value ] || null;
            break;

          case 'c':
            this.uniforms[ name ].value = new Color().setHex( uniform.value );
            break;

          case 'v2':
            this.uniforms[ name ].value = new Vector2().fromArray( uniform.value );
            break;

          case 'v3':
            this.uniforms[ name ].value = new Vector3().fromArray( uniform.value );
            break;

          case 'v4':
            this.uniforms[ name ].value = new Vector4().fromArray( uniform.value );
            break;

          case 'm3':
            this.uniforms[ name ].value = new Matrix3().fromArray( uniform.value );
            break;

          case 'm4':
            this.uniforms[ name ].value = new Matrix4().fromArray( uniform.value );
            break;

          default:
            this.uniforms[ name ].value = uniform.value;

        }

      }

    }

    if ( json.defines !== undefined ) this.defines = json.defines;
    if ( json.vertexShader !== undefined ) this.vertexShader = json.vertexShader;
    if ( json.fragmentShader !== undefined ) this.fragmentShader = json.fragmentShader;
    if ( json.glslVersion !== undefined ) this.glslVersion = json.glslVersion;

    if ( json.extensions !== undefined ) {

      for ( const key in json.extensions ) {

        this.extensions[ key ] = json.extensions[ key ];

      }

    }

    if ( json.lights !== undefined ) this.lights = json.lights;
    if ( json.clipping !== undefined ) this.clipping = json.clipping;

    return this;

  }

}
