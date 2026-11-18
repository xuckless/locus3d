// Off-screen render target description: size, viewport/scissor, attachment textures and depth/stencil settings; behaviour-identical to three.js RenderTarget.
// Translated from three.js r187 src/core/RenderTarget.js

import { EventDispatcher } from './EventDispatcher.ts';
import { Texture } from '../textures/Texture.ts';
import type { TextureParameters } from '../textures/Texture.ts';
import { LinearFilter } from '../constants.ts';
import { Vector4 } from '../math/Vector4.ts';
import { TextureSource } from '../textures/TextureSource.ts';
import type { DepthTexture } from '../textures/DepthTexture.ts';

export interface RenderTargetOptions extends TextureParameters {
  depthBuffer?: boolean | undefined; // true
  stencilBuffer?: boolean | undefined; // false
  resolveColorBuffer?: boolean | undefined; // true
  resolveDepthBuffer?: boolean | undefined; // true
  resolveStencilBuffer?: boolean | undefined; // true
  storeMultisampledColorBuffer?: boolean | undefined; // true
  storeMultisampledDepthBuffer?: boolean | undefined; // true
  storeMultisampledStencilBuffer?: boolean | undefined; // true
  depthTexture?: DepthTexture | null | undefined; // null
  samples?: number | undefined;
  count?: number | undefined;
  depth?: number | undefined;
  multiview?: boolean | undefined;
  useArrayDepthTexture?: boolean | undefined;
}

export interface RenderTargetEventMap {
  dispose: {};
}

/** `RenderTargetOptions` after the defaults are applied: every field the constructor reads is present. */
interface ResolvedRenderTargetOptions extends RenderTargetOptions {
  depthBuffer: boolean;
  stencilBuffer: boolean;
  resolveColorBuffer: boolean;
  resolveDepthBuffer: boolean;
  resolveStencilBuffer: boolean;
  storeMultisampledColorBuffer: boolean;
  storeMultisampledDepthBuffer: boolean;
  storeMultisampledStencilBuffer: boolean;
  depthTexture: DepthTexture | null;
  samples: number;
  count: number;
  depth: number;
  multiview: boolean;
  useArrayDepthTexture: boolean;
}

/** The `{ width, height, depth }` image every attachment texture of a RenderTarget carries. */
interface RenderTargetImage {
  width: number;
  height: number;
  depth: number;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface RenderTarget<TTexture extends Texture | Texture[] = Texture, TEventMap extends RenderTargetEventMap = RenderTargetEventMap> {
  width: number;
  height: number;
  depth: number;
  scissor: Vector4;
  scissorTest: boolean;
  viewport: Vector4;
  textures: TTexture[];
  depthBuffer: boolean;
  stencilBuffer: boolean;
  resolveColorBuffer: boolean;
  resolveDepthBuffer: boolean;
  resolveStencilBuffer: boolean;
  storeMultisampledColorBuffer: boolean;
  storeMultisampledDepthBuffer: boolean;
  storeMultisampledStencilBuffer: boolean;
  // Optional so @types/three's RenderTarget (which declares neither this nor `_setTextureOptions`) stays assignable to this class.
  _depthTexture?: DepthTexture | null;
  samples: number;
  multiview: boolean;
  useArrayDepthTexture: boolean;
}

export class RenderTarget<TTexture extends Texture | Texture[] = Texture, TEventMap extends RenderTargetEventMap = RenderTargetEventMap> extends EventDispatcher<TEventMap> {

  declare readonly isRenderTarget: true;

  constructor( width = 1, height = 1, options: RenderTargetOptions = {} ) {

    super();

    const defaults = {
      generateMipmaps: false,
      internalFormat: null,
      minFilter: LinearFilter,
      depthBuffer: true,
      stencilBuffer: false,
      resolveColorBuffer: true,
      resolveDepthBuffer: true,
      resolveStencilBuffer: true,
      storeMultisampledColorBuffer: true,
      storeMultisampledDepthBuffer: true,
      storeMultisampledStencilBuffer: true,
      depthTexture: null,
      samples: 0,
      count: 1,
      depth: 1,
      multiview: false,
      useArrayDepthTexture: false
    };

    const resolved: ResolvedRenderTargetOptions = Object.assign( defaults, options );

    this.isRenderTarget = true;

    this.width = width;
    this.height = height;
    this.depth = resolved.depth;

    this.scissor = new Vector4( 0, 0, width, height );
    this.scissorTest = false;

    this.viewport = new Vector4( 0, 0, width, height );

    this.textures = [];

    const count = resolved.count;
    for ( let i = 0; i < count; i ++ ) {

      this.textures[ i ] = new Texture( { width: width, height: height, depth: resolved.depth } ) as TTexture;
      ( this.textures[ i ] as Texture ).isRenderTargetTexture = true;
      ( this.textures[ i ] as Texture ).renderTarget = this as unknown as RenderTarget;

    }

    this._setTextureOptions!( resolved );

    this.depthBuffer = resolved.depthBuffer;
    this.stencilBuffer = resolved.stencilBuffer;

    this.resolveColorBuffer = resolved.resolveColorBuffer;
    this.resolveDepthBuffer = resolved.resolveDepthBuffer;
    this.resolveStencilBuffer = resolved.resolveStencilBuffer;

    this.storeMultisampledColorBuffer = resolved.storeMultisampledColorBuffer;
    this.storeMultisampledDepthBuffer = resolved.storeMultisampledDepthBuffer;
    this.storeMultisampledStencilBuffer = resolved.storeMultisampledStencilBuffer;

    this._depthTexture = null;
    this.depthTexture = resolved.depthTexture;

    this.samples = resolved.samples;

    this.multiview = resolved.multiview;

    this.useArrayDepthTexture = resolved.useArrayDepthTexture;

  }

  _setTextureOptions?( options: RenderTargetOptions = {} ): void {

    const values: TextureParameters = {
      minFilter: LinearFilter,
      generateMipmaps: false,
      flipY: false,
      internalFormat: null
    };

    if ( options.mapping !== undefined ) values.mapping = options.mapping;
    if ( options.wrapS !== undefined ) values.wrapS = options.wrapS;
    if ( options.wrapT !== undefined ) values.wrapT = options.wrapT;
    if ( options.wrapR !== undefined ) values.wrapR = options.wrapR;

    if ( options.magFilter !== undefined ) values.magFilter = options.magFilter;
    if ( options.minFilter !== undefined ) values.minFilter = options.minFilter;

    if ( options.format !== undefined ) values.format = options.format;
    if ( options.type !== undefined ) values.type = options.type;
    if ( options.anisotropy !== undefined ) values.anisotropy = options.anisotropy;
    if ( options.colorSpace !== undefined ) values.colorSpace = options.colorSpace;
    if ( options.flipY !== undefined ) values.flipY = options.flipY;
    if ( options.generateMipmaps !== undefined ) values.generateMipmaps = options.generateMipmaps;
    if ( options.mipmapsAutoUpdate !== undefined ) values.mipmapsAutoUpdate = options.mipmapsAutoUpdate;
    if ( options.internalFormat !== undefined ) values.internalFormat = options.internalFormat;

    for ( let i = 0; i < this.textures.length; i ++ ) {

      const texture = this.textures[ i ] as Texture;
      texture.setValues( values );

    }

  }

  get texture(): TTexture {

    return this.textures[ 0 ]!;

  }

  set texture( value: TTexture ) {

    this.textures[ 0 ] = value;

  }

  set depthTexture( current: DepthTexture | null ) {

    const previous = this._depthTexture as DepthTexture | null;

    if ( previous !== null && previous.renderTarget === ( this as unknown as RenderTarget ) ) previous.renderTarget = null;
    if ( current !== null && current.renderTarget === null ) current.renderTarget = this as unknown as RenderTarget;

    this._depthTexture = current;

  }

  get depthTexture(): DepthTexture | null {

    return this._depthTexture as DepthTexture | null;

  }

  setSize( width: number, height: number, depth = 1 ): void {

    if ( this.width !== width || this.height !== height || this.depth !== depth ) {

      this.width = width;
      this.height = height;
      this.depth = depth;

      for ( let i = 0, il = this.textures.length; i < il; i ++ ) {

        const texture = this.textures[ i ] as Texture<RenderTargetImage>;

        texture.image.width = width;
        texture.image.height = height;
        texture.image.depth = depth;

        if ( ( texture as unknown as { isData3DTexture?: boolean } ).isData3DTexture !== true ) { // Fix for #31693

          // TODO: Reconsider setting isArrayTexture flag here and in the ctor of Texture.
          // Maybe a method `isArrayTexture()` or just a getter could replace a flag since
          // both are evaluated on each call?

          texture.isArrayTexture = texture.image.depth > 1;

        }

      }

      this.dispose();

    }

    this.viewport.set( 0, 0, width, height );
    this.scissor.set( 0, 0, width, height );

  }

  clone(): this {

    return new ( this.constructor as new () => this )().copy( this as unknown as RenderTarget );

  }

  copy( source: RenderTarget ): this {

    this.width = source.width;
    this.height = source.height;
    this.depth = source.depth;

    this.scissor.copy( source.scissor );
    this.scissorTest = source.scissorTest;

    this.viewport.copy( source.viewport );

    this.textures.length = 0;

    for ( let i = 0, il = source.textures.length; i < il; i ++ ) {

      const texture = source.textures[ i ]!.clone() as Texture<RenderTargetImage>;

      this.textures[ i ] = texture as TTexture;
      texture.isRenderTargetTexture = true;
      texture.renderTarget = this as unknown as RenderTarget;

      // ensure image object is not shared, see #20328

      const image = Object.assign( {}, source.textures[ i ]!.image );
      texture.source = new TextureSource( image as RenderTargetImage );

    }

    this.depthBuffer = source.depthBuffer;
    this.stencilBuffer = source.stencilBuffer;

    this.resolveColorBuffer = source.resolveColorBuffer;
    this.resolveDepthBuffer = source.resolveDepthBuffer;
    this.resolveStencilBuffer = source.resolveStencilBuffer;

    this.storeMultisampledColorBuffer = source.storeMultisampledColorBuffer;
    this.storeMultisampledDepthBuffer = source.storeMultisampledDepthBuffer;
    this.storeMultisampledStencilBuffer = source.storeMultisampledStencilBuffer;

    if ( source.depthTexture !== null ) {

      if ( source.depthTexture.renderTarget === source ) {

        const depthTexture = source.depthTexture.clone();
        depthTexture.renderTarget = null;
        this.depthTexture = depthTexture;

      } else {

        this.depthTexture = source.depthTexture;

      }

    } else {

      this.depthTexture = null;

    }

    this.samples = source.samples;

    this.multiview = source.multiview;

    this.useArrayDepthTexture = source.useArrayDepthTexture;

    return this;

  }

  dispose(): void {

    ( this as EventDispatcher<RenderTargetEventMap> ).dispatchEvent( { type: 'dispose' } );

  }

}
