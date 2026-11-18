// Type-level test (checked by `pnpm typecheck`): the texture classes are assignable to @types/three's declarations, and the reverse where it can hold.
// The reverse direction of every Texture subclass is a pinned gap with one cause: Texture.renderTarget reaches RenderTarget.scissor / viewport,
// a Vector4, and @types/three's Vector4 is not assignable to ours (ours has `clampLength`, which @types/three omits; see math/types.test.ts).
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { Texture } from './Texture.ts';
import type { TextureJSON, TextureParameters } from './Texture.ts';
import { TextureSource, Source } from './TextureSource.ts';
import type { TextureSourceJSON } from './TextureSource.ts';
import { CanvasTexture } from './CanvasTexture.ts';
import { CompressedTexture } from './CompressedTexture.ts';
import { CompressedArrayTexture } from './CompressedArrayTexture.ts';
import { CompressedCubeTexture } from './CompressedCubeTexture.ts';
import { CubeTexture } from './CubeTexture.ts';
import { CubeDepthTexture } from './CubeDepthTexture.ts';
import { Data3DTexture } from './Data3DTexture.ts';
import { DataArrayTexture } from './DataArrayTexture.ts';
import { DataTexture } from './DataTexture.ts';
import { DepthTexture } from './DepthTexture.ts';
import { ExternalTexture } from './ExternalTexture.ts';
import { FramebufferTexture } from './FramebufferTexture.ts';
import { HTMLTexture } from './HTMLTexture.ts';
import { VideoTexture } from './VideoTexture.ts';
import { VideoFrameTexture } from './VideoFrameTexture.ts';

it('TextureSource <-> THREE.TextureSource', () => {
  const a: THREE.TextureSource<null> = new TextureSource<null>(null);
  const b: TextureSource<null> = new THREE.TextureSource<null>(null);
  const json: TextureSourceJSON = a.toJSON();
  const theirs: THREE.TextureSourceJSON = json;
  expect([a, b, theirs]).toHaveLength(3);
});

it('Source <-> THREE.Source', () => {
  const a: THREE.Source<null> = new Source<null>(null);
  const b: Source<null> = new THREE.Source<null>(null);
  expect([a, b]).toHaveLength(2);
});

it('Texture <-> THREE.Texture', () => {
  const a: THREE.Texture = new Texture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: Texture = new THREE.Texture();
  const json: TextureJSON = a.toJSON();
  const theirs: THREE.TextureJSON = new Texture().toJSON();
  const params: TextureParameters = {} satisfies THREE.TextureParameters;
  // `onUpdate` takes the texture as `any` (see Texture.ts), so a callback typed with @types/three's Texture is accepted
  new Texture().onUpdate = (texture: THREE.Texture) => void texture;
  expect([a, b, json, theirs, params]).toHaveLength(5);
});

it('CanvasTexture <-> THREE.CanvasTexture', () => {
  const a: THREE.CanvasTexture = new CanvasTexture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: CanvasTexture = new THREE.CanvasTexture(undefined as unknown as HTMLCanvasElement);
  expect([a, b]).toHaveLength(2);
});

it('CompressedTexture family <-> THREE', () => {
  const a: THREE.CompressedTexture = new CompressedTexture(undefined, 1, 1);
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: CompressedTexture = new THREE.CompressedTexture(undefined, 1, 1);
  const c: THREE.CompressedArrayTexture = new CompressedArrayTexture([], 1, 1, 1, THREE.RGBA_S3TC_DXT1_Format);
  // @ts-expect-error reverse direction: see the note at the top of the file
  const d: CompressedArrayTexture = new THREE.CompressedArrayTexture([], 1, 1, 1, THREE.RGBA_S3TC_DXT1_Format);
  const e: THREE.CompressedCubeTexture = new CompressedCubeTexture([{ width: 1, height: 1 }]);
  // @ts-expect-error reverse direction: see the note at the top of the file
  const f: CompressedCubeTexture = new THREE.CompressedCubeTexture([{ width: 1, height: 1 }]);
  expect([a, b, c, d, e, f]).toHaveLength(6);
});

it('CubeTexture <-> THREE.CubeTexture', () => {
  const a: THREE.CubeTexture = new CubeTexture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: CubeTexture = new THREE.CubeTexture();
  expect([a, b]).toHaveLength(2);
});

it('CubeDepthTexture and DepthTexture <-> THREE', () => {
  const a: THREE.CubeDepthTexture = new CubeDepthTexture(1);
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: CubeDepthTexture = new THREE.CubeDepthTexture(1);
  const c: THREE.DepthTexture = new DepthTexture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const d: DepthTexture = new THREE.DepthTexture();
  expect([a, b, c, d]).toHaveLength(4);
});

it('data textures <-> THREE', () => {
  const a: THREE.DataTexture = new DataTexture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: DataTexture = new THREE.DataTexture();
  const c: THREE.Data3DTexture = new Data3DTexture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const d: Data3DTexture = new THREE.Data3DTexture();
  // @types/three declares `DataArrayTexture.wrapR: boolean`, but the runtime holds a wrapping constant (as for Data3DTexture); we type the runtime.
  // @ts-expect-error wrapR: Wrapping is not assignable to @types/three's boolean
  const e: THREE.DataArrayTexture = new DataArrayTexture();
  // @ts-expect-error reverse direction: wrapR: boolean is not assignable to Wrapping (and see the note at the top of the file)
  const f: DataArrayTexture = new THREE.DataArrayTexture();
  expect([a, b, c, d, e, f]).toHaveLength(6);
});

it('ExternalTexture, FramebufferTexture and HTMLTexture <-> THREE', () => {
  const a: THREE.ExternalTexture = new ExternalTexture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: ExternalTexture = new THREE.ExternalTexture();
  const c: THREE.FramebufferTexture = new FramebufferTexture(1, 1);
  // @ts-expect-error reverse direction: see the note at the top of the file
  const d: FramebufferTexture = new THREE.FramebufferTexture(1, 1);
  const e: THREE.HTMLTexture = new HTMLTexture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const f: HTMLTexture = new THREE.HTMLTexture();
  expect([a, b, c, d, e, f]).toHaveLength(6);
});

it('VideoTexture and VideoFrameTexture <-> THREE', () => {
  const video = {} as unknown as HTMLVideoElement; // no video API: the texture just never registers a frame callback
  const a: THREE.VideoTexture = new VideoTexture(video);
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: VideoTexture = new THREE.VideoTexture(video);
  const c: THREE.VideoFrameTexture = new VideoFrameTexture();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const d: VideoFrameTexture = new THREE.VideoFrameTexture();
  expect([a, b, c, d]).toHaveLength(4);
});
