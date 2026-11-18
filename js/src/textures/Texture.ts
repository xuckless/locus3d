// Base class of all textures: CPU-side description (source, sampling, uv transform, version counters) of GPU texture data; behaviour-identical to three.js Texture.
// Translated from three.js r187 src/textures/Texture.js

import { EventDispatcher } from '../core/EventDispatcher.ts';
import {
  MirroredRepeatWrapping,
  ClampToEdgeWrapping,
  RepeatWrapping,
  UnsignedByteType,
  RGBAFormat,
  LinearMipmapLinearFilter,
  LinearFilter,
  UVMapping,
  NoColorSpace,
} from '../constants.ts';
import type {
  AnyMapping,
  AnyPixelFormat,
  ColorSpace,
  MagnificationTextureFilter,
  Mapping,
  MinificationTextureFilter,
  PixelFormat,
  PixelFormatGPU,
  TextureDataType,
  Wrapping,
} from '../constants.ts';
import type { RenderTarget } from '../core/RenderTarget.ts';
import { generateUUID } from '../math/MathUtils.ts';
import { Vector2 } from '../math/Vector2.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Matrix3 } from '../math/Matrix3.ts';
import { TextureSource } from './TextureSource.ts';
import { warn } from '../utils.ts';
import type { CompressedTextureMipmap } from './CompressedTexture.ts';
import type { CubeTexture } from './CubeTexture.ts';
import type { TextureSerializationMeta } from './TexturesInterfaces.ts';

let _textureId = 0;

const _tempVec3 = /*@__PURE__*/ new Vector3();

/** The values `Texture.setValues` (and RenderTarget options) accept; DOM upload fields are not part of it. */
export interface TextureParameters {
  mapping?: AnyMapping | undefined;
  wrapS?: Wrapping | undefined;
  wrapT?: Wrapping | undefined;
  wrapR?: Wrapping | undefined;
  format?: PixelFormat | undefined;
  internalFormat?: PixelFormatGPU | null | undefined;
  type?: TextureDataType | undefined;
  colorSpace?: ColorSpace | undefined;
  magFilter?: MagnificationTextureFilter | undefined;
  minFilter?: MinificationTextureFilter | undefined;
  anisotropy?: number | undefined;
  flipY?: boolean | undefined;
  generateMipmaps?: boolean | undefined;
  mipmapsAutoUpdate?: boolean | undefined;
}

export interface TextureJSON {
  metadata: { version: number; type: string; generator: string };
  uuid: string;
  name: string;
  image: string;
  mapping: AnyMapping;
  channel: number;
  repeat: [x: number, y: number];
  offset: [x: number, y: number];
  center: [x: number, y: number];
  rotation: number;
  wrap: [wrapS: number, wrapT: number];
  format: AnyPixelFormat;
  internalFormat: PixelFormatGPU | null;
  type: TextureDataType;
  colorSpace: string;
  minFilter: MinificationTextureFilter;
  magFilter: MagnificationTextureFilter;
  anisotropy: number;
  flipY: boolean;
  generateMipmaps: boolean;
  mipmapsAutoUpdate: boolean;
  premultiplyAlpha: boolean;
  unpackAlignment: number;
  userData?: Record<string, unknown>;
}

export interface TextureEventMap {
  dispose: {};
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Texture<TImage = unknown, TEventMap extends TextureEventMap = TextureEventMap> {
  readonly id: number;
  uuid: string;
  name: string;
  source: TextureSource<TImage>;
  mipmaps: CompressedTextureMipmap[] | CubeTexture[] | HTMLCanvasElement[];
  mapping: AnyMapping;
  channel: number;
  wrapS: Wrapping;
  wrapT: Wrapping;
  magFilter: MagnificationTextureFilter;
  minFilter: MinificationTextureFilter;
  anisotropy: number;
  format: AnyPixelFormat;
  internalFormat: PixelFormatGPU | null;
  type: TextureDataType;
  offset: Vector2;
  repeat: Vector2;
  center: Vector2;
  rotation: number;
  matrixAutoUpdate: boolean;
  matrix: Matrix3;
  generateMipmaps: boolean;
  mipmapsAutoUpdate: boolean;
  premultiplyAlpha: boolean;
  flipY: boolean;
  unpackAlignment: number;
  colorSpace: string;
  userData: Record<string, any>;
  updateRanges: Array<{ start: number; count: number }>;
  version: number;
  // The parameter is `any`: typed as Texture it would require @types/three's Texture to be assignable to ours (function parameters are
  // contravariant), which cannot hold since our Vector4 has `clampLength` (see math/types.test.ts) and Texture reaches Vector4 through `renderTarget`.
  onUpdate: ( ( texture: any ) => void ) | null;
  renderTarget: RenderTarget | null;
  isRenderTargetTexture: boolean;
  isArrayTexture: boolean;
  pmremVersion: number;
  isPMREMTexture: boolean;
  normalized: boolean;
}

export class Texture<TImage = unknown, TEventMap extends TextureEventMap = TextureEventMap> extends EventDispatcher<TEventMap> {

  declare readonly isTexture: true;

  static DEFAULT_IMAGE: null = null;

  static DEFAULT_MAPPING: Mapping = UVMapping;

  static DEFAULT_ANISOTROPY = 1;

  constructor( image?: TImage, mapping?: Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter?: MagnificationTextureFilter, minFilter?: MinificationTextureFilter, format?: PixelFormat, type?: TextureDataType, anisotropy?: number, colorSpace?: ColorSpace );
  constructor( image: TImage, mapping: Mapping, wrapS: Wrapping, wrapT: Wrapping, magFilter: MagnificationTextureFilter, minFilter: MinificationTextureFilter, format: PixelFormat, type: TextureDataType, anisotropy: number );
  constructor( image: TImage = Texture.DEFAULT_IMAGE as TImage, mapping: Mapping = Texture.DEFAULT_MAPPING, wrapS: Wrapping = ClampToEdgeWrapping, wrapT: Wrapping = ClampToEdgeWrapping, magFilter: MagnificationTextureFilter = LinearFilter, minFilter: MinificationTextureFilter = LinearMipmapLinearFilter, format: PixelFormat = RGBAFormat, type: TextureDataType = UnsignedByteType, anisotropy: number = Texture.DEFAULT_ANISOTROPY, colorSpace: ColorSpace = NoColorSpace ) {

    super();

    this.isTexture = true;

    Object.defineProperty( this, 'id', { value: _textureId ++ } );

    this.uuid = generateUUID();

    this.name = '';

    this.source = new TextureSource( image );

    this.mipmaps = [];

    this.mapping = mapping;

    this.channel = 0;

    this.wrapS = wrapS;

    this.wrapT = wrapT;

    this.magFilter = magFilter;

    this.minFilter = minFilter;

    this.anisotropy = anisotropy;

    this.format = format;

    this.internalFormat = null;

    this.type = type;

    this.offset = new Vector2( 0, 0 );

    this.repeat = new Vector2( 1, 1 );

    this.center = new Vector2( 0, 0 );

    this.rotation = 0;

    this.matrixAutoUpdate = true;

    this.matrix = new Matrix3();

    this.generateMipmaps = true;

    this.mipmapsAutoUpdate = true;

    this.premultiplyAlpha = false;

    this.flipY = true;

    this.unpackAlignment = 4; // valid values: 1, 2, 4, 8 (see http://www.khronos.org/opengles/sdk/docs/man/xhtml/glPixelStorei.xml)

    this.colorSpace = colorSpace;

    this.userData = {};

    this.updateRanges = [];

    this.version = 0;

    this.onUpdate = null;

    this.renderTarget = null;

    this.isRenderTargetTexture = false;

    this.isArrayTexture = image && ( image as any ).depth && ( image as any ).depth > 1 ? true : false;

    this.pmremVersion = 0;

    this.isPMREMTexture = false;

    this.normalized = false;

  }

  get width(): number {

    return this.source.getSize( _tempVec3 ).x;

  }

  get height(): number {

    return this.source.getSize( _tempVec3 ).y;

  }

  get depth(): number {

    return this.source.getSize( _tempVec3 ).z;

  }

  get image(): TImage {

    return this.source.data;

  }

  set image( value: TImage ) {

    this.source.data = value;

  }

  updateMatrix(): void {

    this.matrix.setUvTransform( this.offset.x, this.offset.y, this.repeat.x, this.repeat.y, this.rotation, this.center.x, this.center.y );

  }

  addUpdateRange( start: number, count: number ): void {

    this.updateRanges.push( { start, count } );

  }

  clearUpdateRanges(): void {

    this.updateRanges.length = 0;

  }

  clone(): this {

    return new ( this.constructor as new () => this )().copy( this );

  }

  copy( source: Texture<TImage> ): this {

    this.name = source.name;

    this.source = source.source;
    this.mipmaps = source.mipmaps.slice( 0 );

    this.mapping = source.mapping;
    this.channel = source.channel;

    this.wrapS = source.wrapS;
    this.wrapT = source.wrapT;

    this.magFilter = source.magFilter;
    this.minFilter = source.minFilter;

    this.anisotropy = source.anisotropy;

    this.format = source.format;
    this.internalFormat = source.internalFormat;
    this.type = source.type;
    this.normalized = source.normalized;

    this.offset.copy( source.offset );
    this.repeat.copy( source.repeat );
    this.center.copy( source.center );
    this.rotation = source.rotation;

    this.matrixAutoUpdate = source.matrixAutoUpdate;
    this.matrix.copy( source.matrix );

    this.generateMipmaps = source.generateMipmaps;
    this.mipmapsAutoUpdate = source.mipmapsAutoUpdate;
    this.premultiplyAlpha = source.premultiplyAlpha;
    this.flipY = source.flipY;
    this.unpackAlignment = source.unpackAlignment;
    this.colorSpace = source.colorSpace;

    this.renderTarget = source.renderTarget;
    this.isRenderTargetTexture = source.isRenderTargetTexture;
    this.isPMREMTexture = source.isPMREMTexture;
    this.isArrayTexture = source.isArrayTexture;

    this.userData = JSON.parse( JSON.stringify( source.userData ) );

    this.needsUpdate = true;

    return this;

  }

  setValues( values: TextureParameters ): void {

    for ( const key in values ) {

      const newValue = ( values as Record<string, any> )[ key ];

      if ( newValue === undefined ) {

        warn( `Texture.setValues(): parameter '${ key }' has value of undefined.` );
        continue;

      }

      const currentValue = ( this as Record<string, any> )[ key ];

      if ( currentValue === undefined ) {

        warn( `Texture.setValues(): property '${ key }' does not exist.` );
        continue;

      }

      if ( ( currentValue && newValue ) && ( currentValue.isVector2 && newValue.isVector2 ) ) {

        currentValue.copy( newValue );

      } else if ( ( currentValue && newValue ) && ( currentValue.isVector3 && newValue.isVector3 ) ) {

        currentValue.copy( newValue );

      } else if ( ( currentValue && newValue ) && ( currentValue.isMatrix3 && newValue.isMatrix3 ) ) {

        currentValue.copy( newValue );

      } else {

        ( this as Record<string, any> )[ key ] = newValue;

      }

    }

  }

  toJSON( meta?: string | {} ): TextureJSON {

    const isRootObject = ( meta === undefined || typeof meta === 'string' );

    if ( ! isRootObject && ( meta as TextureSerializationMeta ).textures[ this.uuid ] !== undefined ) {

      return ( meta as TextureSerializationMeta ).textures[ this.uuid ] as TextureJSON;

    }

    const output: TextureJSON & { normalized: boolean } = {

      metadata: {
        version: 4.7,
        type: 'Texture',
        generator: 'Texture.toJSON'
      },

      uuid: this.uuid,
      name: this.name,

      image: this.source.toJSON( meta ).uuid,

      mapping: this.mapping,
      channel: this.channel,

      repeat: [ this.repeat.x, this.repeat.y ],
      offset: [ this.offset.x, this.offset.y ],
      center: [ this.center.x, this.center.y ],
      rotation: this.rotation,

      wrap: [ this.wrapS, this.wrapT ],

      format: this.format,
      internalFormat: this.internalFormat,
      type: this.type,
      normalized: this.normalized,
      colorSpace: this.colorSpace,

      minFilter: this.minFilter,
      magFilter: this.magFilter,
      anisotropy: this.anisotropy,

      flipY: this.flipY,

      generateMipmaps: this.generateMipmaps,
      mipmapsAutoUpdate: this.mipmapsAutoUpdate,
      premultiplyAlpha: this.premultiplyAlpha,
      unpackAlignment: this.unpackAlignment

    };

    if ( Object.keys( this.userData ).length > 0 ) output.userData = this.userData;

    if ( ! isRootObject ) {

      ( meta as TextureSerializationMeta ).textures[ this.uuid ] = output;

    }

    return output;

  }

  dispose(): void {

    ( this as EventDispatcher<TextureEventMap> ).dispatchEvent( { type: 'dispose' } );

  }

  transformUv( uv: Vector2 ): Vector2 {

    if ( this.mapping !== UVMapping ) return uv;

    uv.applyMatrix3( this.matrix );

    if ( uv.x < 0 || uv.x > 1 ) {

      switch ( this.wrapS ) {

        case RepeatWrapping:

          uv.x = uv.x - Math.floor( uv.x );
          break;

        case ClampToEdgeWrapping:

          uv.x = uv.x < 0 ? 0 : 1;
          break;

        case MirroredRepeatWrapping:

          if ( Math.abs( Math.floor( uv.x ) % 2 ) === 1 ) {

            uv.x = Math.ceil( uv.x ) - uv.x;

          } else {

            uv.x = uv.x - Math.floor( uv.x );

          }

          break;

      }

    }

    if ( uv.y < 0 || uv.y > 1 ) {

      switch ( this.wrapT ) {

        case RepeatWrapping:

          uv.y = uv.y - Math.floor( uv.y );
          break;

        case ClampToEdgeWrapping:

          uv.y = uv.y < 0 ? 0 : 1;
          break;

        case MirroredRepeatWrapping:

          if ( Math.abs( Math.floor( uv.y ) % 2 ) === 1 ) {

            uv.y = Math.ceil( uv.y ) - uv.y;

          } else {

            uv.y = uv.y - Math.floor( uv.y );

          }

          break;

      }

    }

    if ( this.flipY ) {

      uv.y = 1 - uv.y;

    }

    return uv;

  }

  set needsUpdate( value: boolean ) {

    if ( value === true ) {

      this.version ++;
      this.source.needsUpdate = true;

    }

  }

  set needsPMREMUpdate( value: boolean ) {

    if ( value === true ) {

      this.pmremVersion ++;

    }

  }

}
