// Type-level test (checked by `pnpm typecheck`): the loader classes and @types/three's declarations are mutually assignable, with the gaps pinned below.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { LoadingManager, DefaultLoadingManager } from './LoadingManager.ts';
import { Loader } from './Loader.ts';
import { Cache } from './Cache.ts';
import { LoaderUtils } from './LoaderUtils.ts';
import { FileLoader } from './FileLoader.ts';
import { ImageLoader } from './ImageLoader.ts';
import { ImageBitmapLoader } from './ImageBitmapLoader.ts';
import { TextureLoader } from './TextureLoader.ts';
import { CubeTextureLoader } from './CubeTextureLoader.ts';
import { DataTextureLoader } from './DataTextureLoader.ts';
import { CompressedTextureLoader } from './CompressedTextureLoader.ts';
import { AnimationLoader } from './AnimationLoader.ts';
import { AudioLoader } from './AudioLoader.ts';
import { BufferGeometryLoader } from './BufferGeometryLoader.ts';
import { MaterialLoader } from './MaterialLoader.ts';
import { ObjectLoader } from './ObjectLoader.ts';

it('LoadingManager <-> THREE.LoadingManager', () => {
  const a: THREE.LoadingManager = new LoadingManager();
  const b: LoadingManager = new THREE.LoadingManager();
  const c: LoadingManager = DefaultLoadingManager;
  const d: THREE.LoadingManager = THREE.DefaultLoadingManager;
  expect([a, b, c, d]).toHaveLength(4);
});

it('Loader <-> THREE.Loader', () => {
  const a: THREE.Loader = new Loader();
  const b: Loader = new THREE.Loader();
  const c: string = Loader.DEFAULT_MATERIAL_NAME;
  const d: string = THREE.Loader.DEFAULT_MATERIAL_NAME;
  expect([a, b, c, d]).toHaveLength(4);
});

it('Cache and LoaderUtils <-> THREE', () => {
  const a: typeof THREE.Cache = Cache;
  const b: typeof Cache = THREE.Cache;
  const c: typeof THREE.LoaderUtils = LoaderUtils;
  const d: typeof LoaderUtils = THREE.LoaderUtils;
  expect([a, b, c, d]).toHaveLength(4);
});

it('FileLoader <-> THREE.FileLoader', () => {
  const a: THREE.FileLoader = new FileLoader();
  const b: FileLoader = new THREE.FileLoader();
  expect([a, b]).toHaveLength(2);
});

it('ImageLoader and ImageBitmapLoader <-> THREE', () => {
  const a: THREE.ImageLoader = new ImageLoader();
  const b: ImageLoader = new THREE.ImageLoader();
  const c: THREE.ImageBitmapLoader = new ImageBitmapLoader();
  const d: ImageBitmapLoader = new THREE.ImageBitmapLoader();
  expect([a, b, c, d]).toHaveLength(4);
});

// The reverse direction of every loader that produces a Texture (or AnimationClip) is a pinned gap with one cause: @types/three's Texture /
// CubeTexture / CompressedTexture / AnimationClip are not assignable to ours (Texture.renderTarget reaches Vector4, see textures/types.test.ts
// and math/types.test.ts), and the loaders' `load` callbacks receive them.
it('texture loaders <-> THREE', () => {
  const a: THREE.TextureLoader = new TextureLoader();
  // @ts-expect-error pinned: THREE.Texture is not assignable to our Texture (Vector4.clampLength), which `load`'s callback receives
  const b: TextureLoader = new THREE.TextureLoader();
  const c: THREE.CubeTextureLoader = new CubeTextureLoader();
  // @ts-expect-error pinned: THREE.CubeTexture is not assignable to our CubeTexture (same cause)
  const d: CubeTextureLoader = new THREE.CubeTextureLoader();
  const e: THREE.CompressedTextureLoader = new CompressedTextureLoader();
  // @ts-expect-error pinned: THREE.CompressedTexture is not assignable to our CompressedTexture (same cause)
  const f: CompressedTextureLoader = new THREE.CompressedTextureLoader();
  expect([a, b, c, d, e, f]).toHaveLength(6);
});

it('DataTextureLoader <-> THREE.DataTextureLoader', () => {
  class Mine extends DataTextureLoader { override parse(): { width: number } { return { width: 1 }; } }
  class Theirs extends THREE.DataTextureLoader { parse(): THREE.DataTextureLoaderTexData { return {}; } }
  const a: THREE.DataTextureLoader = new Mine();
  // @ts-expect-error pinned: our `_applyTexData` is a real prototype member that @types/three omits (internal there)
  const b: DataTextureLoader = new Theirs();
  expect([a, b]).toHaveLength(2);
});

it('AnimationLoader and AudioLoader <-> THREE', () => {
  const a: THREE.AnimationLoader = new AnimationLoader();
  // @ts-expect-error pinned: THREE.AnimationClip is not assignable to our AnimationClip (its tracks reach Vector4 through KeyframeTrack), which `load`'s callback receives
  const b: AnimationLoader = new THREE.AnimationLoader();
  const c: THREE.AudioLoader = new AudioLoader();
  const d: AudioLoader = new THREE.AudioLoader();
  expect([a, b, c, d]).toHaveLength(4);
});

// The reverse direction of these three is pinned: @types/three's BufferGeometry / Material / Object3D (the `load` callbacks' data) are not assignable
// to ours (the Euler and Vector4 differences documented in core/object3d-types.test.ts and textures/types.test.ts), and ObjectLoader additionally
// has runtime members @types/three omits (`parseShapes`, `parseSkeletons`, `bindSkeletons`, `bindLightTargets`) and a `parseObject` that takes the textures.
it('BufferGeometryLoader, MaterialLoader, ObjectLoader <-> THREE', () => {
  const a: THREE.BufferGeometryLoader = new BufferGeometryLoader();
  // @ts-expect-error pinned: THREE.BufferGeometry is not assignable to our BufferGeometry, which `load`'s callback receives
  const b: BufferGeometryLoader = new THREE.BufferGeometryLoader();
  // @ts-expect-error pinned: our Material is not assignable to THREE.Material (the Euler difference, through Material's textures)
  const c: THREE.MaterialLoader = new MaterialLoader();
  // @ts-expect-error pinned: THREE.Material is not assignable to our Material, which `load`'s callback receives
  const d: MaterialLoader = new THREE.MaterialLoader();
  // @ts-expect-error pinned: our Object3D is not assignable to THREE.Object3D (the Euler difference)
  const e: THREE.ObjectLoader = new ObjectLoader();
  // @ts-expect-error pinned: THREE.Object3D is not assignable to our Object3D, and @types/three omits parseShapes and the bind methods
  const f: ObjectLoader = new THREE.ObjectLoader();
  expect([a, b, c, d, e, f]).toHaveLength(6);
});
