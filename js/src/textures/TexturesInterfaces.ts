// Minimal structural shapes of DOM / GPU objects that the texture classes accept (no runtime imports, no cycles).

/** The WebGPU texture handle ExternalTexture stores; nothing is read from it. */
export interface GPUTextureLike {}

/** What VideoTexture reads from its video: the optional frame-callback API and the ready state. */
export interface VideoFrameCallbackLike {
  requestVideoFrameCallback?( callback: () => void ): number;
  cancelVideoFrameCallback?( handle: number ): void;
  readyState?: number;
  HAVE_CURRENT_DATA?: number;
}

/** What HTMLTexture reads from its element's parent: the experimental paint hooks. */
export interface PaintableParentLike {
  onpaint?: ( () => void ) | null;
  requestPaint?(): void;
}

/** The `meta` object Texture / TextureSource `toJSON` fill in while serializing a scene (ObjectLoader format). */
export interface TextureSerializationMeta {
  images: Record<string, unknown>;
  textures: Record<string, unknown>;
}
