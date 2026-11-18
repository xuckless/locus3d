// VideoTexture fed by explicit VideoFrame objects (WebCodecs) instead of a video element; behaviour-identical to three.js VideoFrameTexture.
// Translated from three.js r187 src/textures/VideoFrameTexture.js

import type { MagnificationTextureFilter, Mapping, MinificationTextureFilter, PixelFormat, TextureDataType, Wrapping } from '../constants.ts';
import { VideoTexture } from './VideoTexture.ts';

export class VideoFrameTexture extends VideoTexture<VideoFrame | {}> {

  declare readonly isVideoFrameTexture: true;

  constructor( mapping?: Mapping, wrapS?: Wrapping, wrapT?: Wrapping, magFilter?: MagnificationTextureFilter, minFilter?: MinificationTextureFilter, format?: PixelFormat, type?: TextureDataType, anisotropy?: number ) {

    super( {}, mapping, wrapS, wrapT, magFilter, minFilter, format, type, anisotropy );

    this.isVideoFrameTexture = true;

  }

  override update(): void {

    // overwrites `VideoTexture.update()` with an empty method since this type of texture is updated via `setFrame()`.

  }

  override clone(): this {

    return new ( this.constructor as new () => this )().copy( this ); // restoring Texture.clone()

  }

  setFrame( frame: unknown ): void {

    this.image = frame as VideoFrame;
    this.needsUpdate = true;

  }

}
