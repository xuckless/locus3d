// Texture updated from a playing video (per decoded frame when the browser supports it); behaviour-identical to three.js VideoTexture.
// Translated from three.js r187 src/textures/VideoTexture.js

import { LinearFilter } from '../constants.ts';
import type { MagnificationTextureFilter, Mapping, MinificationTextureFilter, PixelFormat, TextureDataType, Wrapping } from '../constants.ts';
import { Texture } from './Texture.ts';
import type { VideoFrameCallbackLike } from './TexturesInterfaces.ts';

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface VideoTexture<TVideo = HTMLVideoElement> {
  magFilter: MagnificationTextureFilter;
  minFilter: MinificationTextureFilter;
  generateMipmaps: boolean;
  // Optional so @types/three's VideoTexture (which does not declare it) stays assignable to this class.
  _requestVideoFrameCallbackId?: number;
}

export class VideoTexture<TVideo = HTMLVideoElement> extends Texture<TVideo> {

  declare readonly isVideoTexture: true;

  constructor( video: TVideo, mapping?: Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter: MagnificationTextureFilter = LinearFilter, minFilter: MinificationTextureFilter = LinearFilter, format?: PixelFormat, type?: TextureDataType, anisotropy?: number ) {

    super( video, mapping, wrapS, wrapT, magFilter, minFilter, format, type, anisotropy );

    this.isVideoTexture = true;

    this.generateMipmaps = false;

    this._requestVideoFrameCallbackId = 0;

    const scope = this;

    function updateVideo() {

      scope.needsUpdate = true;
      scope._requestVideoFrameCallbackId = ( video as VideoFrameCallbackLike ).requestVideoFrameCallback!( updateVideo );

    }

    if ( 'requestVideoFrameCallback' in ( video as object ) ) {

      this._requestVideoFrameCallbackId = ( video as VideoFrameCallbackLike ).requestVideoFrameCallback!( updateVideo );

    }

  }

  override clone(): this {

    return new ( this.constructor as new ( video: TVideo ) => this )( this.image ).copy( this );

  }

  update(): void {

    const video = this.image as VideoFrameCallbackLike;
    const hasVideoFrameCallback = 'requestVideoFrameCallback' in video;

    if ( hasVideoFrameCallback === false && video.readyState! >= video.HAVE_CURRENT_DATA! ) {

      this.needsUpdate = true;

    }

  }

  override dispose(): void {

    if ( this._requestVideoFrameCallbackId !== 0 ) {

      ( this.source.data as VideoFrameCallbackLike ).cancelVideoFrameCallback!( this._requestVideoFrameCallbackId! );

      this._requestVideoFrameCallbackId = 0;

    }

    super.dispose();

  }

}
