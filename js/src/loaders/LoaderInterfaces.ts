// Minimal structural shapes of the DOM / WebAudio objects the loaders accept (type-only imports, no runtime cycles).

import type { AttributeGPUType, ColorSpace, MagnificationTextureFilter, MinificationTextureFilter, PixelFormat, TextureDataType, Usage, Wrapping } from '../constants.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import type { CompressedTextureMipmap } from '../textures/CompressedTexture.ts';
import type { CubeTexture } from '../textures/CubeTexture.ts';
import type { DataTextureImageData } from '../textures/DataTexture.ts';

/** What AudioLoader needs from a native audio context: callback-style `decodeAudioData` that also returns a promise. */
export interface AudioContextLike {
  decodeAudioData( audioData: ArrayBuffer, successCallback?: ( buffer: AudioBuffer ) => void, errorCallback?: ( error: unknown ) => void ): Promise<AudioBuffer>;
}

/** The constructor `window.AudioContext` / `window.webkitAudioContext` (what `audio/AudioContext.getContext` instantiates). */
export type AudioContextConstructorLike = new () => AudioContextLike;

/** The `parse` result `DataTextureLoader` applies to its texture (a loader subclass produces it from the file bytes). */
export interface DataTextureLoaderTexData {
  image?: DataTextureImageData | undefined;
  width?: number | undefined;
  height?: number | undefined;
  data?: TypedArray | undefined;
  format?: PixelFormat | undefined;
  type?: TextureDataType | undefined;
  flipY?: boolean | undefined;
  wrapS?: Wrapping | undefined;
  wrapT?: Wrapping | undefined;
  anisotropy?: number | undefined;
  generateMipmaps?: boolean | undefined;
  colorSpace?: ColorSpace | undefined;
  magFilter?: MagnificationTextureFilter | undefined;
  minFilter?: MinificationTextureFilter | undefined;
  mipmaps?: CompressedTextureMipmap[] | CubeTexture[] | HTMLCanvasElement[] | undefined;
  mipmapCount?: number | undefined;
}

/** What `CompressedTextureLoader` reads from its subclass `parse( buffer, true )` result. */
export interface CompressedTextureLoaderTexData {
  width: number;
  height: number;
  format: number;
  mipmaps: unknown[];
  mipmapCount: number;
  isCubemap: boolean;
}

/** One face (or the whole image) of a compressed texture while a CompressedTextureLoader is still filling it in. */
export interface CompressedFaceImage {
  width?: number;
  height?: number;
  format?: number;
  mipmaps?: unknown[];
}

/** One attribute (or morph attribute) of a serialized geometry, as BufferGeometryLoader reads it. */
export interface BufferGeometryLoaderAttributeJSON {
  isInterleavedBufferAttribute?: boolean;
  isInstancedBufferAttribute?: boolean;
  /** uuid of an interleaved buffer (interleaved attributes only). */
  data: string;
  itemSize: number;
  offset: number;
  normalized: boolean;
  type: string;
  array: number[];
  name?: string;
  usage?: Usage;
  gpuType?: AttributeGPUType;
}

/** What BufferGeometryLoader.parse reads of a serialized BufferGeometry / InstancedBufferGeometry (also the old `drawcalls` / `offsets` group names). */
export interface BufferGeometryLoaderJSON {
  isInstancedBufferGeometry?: boolean;
  name?: string;
  userData?: Record<string, unknown>;
  data: {
    index?: { type: string; array: number[] };
    attributes: Record<string, BufferGeometryLoaderAttributeJSON>;
    morphAttributes?: Record<string, BufferGeometryLoaderAttributeJSON[]>;
    morphTargetsRelative?: boolean;
    groups?: { start: number; count: number; materialIndex?: number }[];
    drawcalls?: { start: number; count: number; materialIndex?: number }[];
    offsets?: { start: number; count: number; materialIndex?: number }[];
    boundingSphere?: { center: [ number, number, number ]; radius: number };
    interleavedBuffers?: Record<string, { uuid: string; buffer: string; type: string; stride: number; usage?: Usage }>;
    arrayBuffers?: Record<string, number[]>;
  };
}

/** A geometry class `ObjectLoader.registerGeometry` accepts: it restores its instances from JSON (the shapes by uuid are for shape-based geometries). */
export interface GeometryClassLike {
  fromJSON( data: unknown, shapes?: { [ key: string ]: unknown } ): unknown;
}
