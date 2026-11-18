// Differential test harness: runs identical randomized operations against real `three` and locus3d and compares
// every observable result bit-for-bit (Object.is on numbers, own-key order, return identity, warnings, onChange calls).
import { expect, it } from 'vitest';
import * as THREE from 'three';
// Earcut is not part of three's public exports, but the package ships its source module.
import { Earcut as REAL_EARCUT } from 'three/src/extras/Earcut.js';
// The same for three's uniform helpers: the build only exports the legacy `UniformsUtils` object, not the individual functions.
import * as REAL_UNIFORMS_FNS from 'three/src/renderers/shaders/UniformsUtils.js';
import { Color } from '../../js/src/math/Color.ts';
import { ColorManagement } from '../../js/src/math/ColorManagement.ts';
import { Euler } from '../../js/src/math/Euler.ts';
import { MathUtils } from '../../js/src/math/MathUtils.ts';
import { Matrix2 } from '../../js/src/math/Matrix2.ts';
import { Matrix3 } from '../../js/src/math/Matrix3.ts';
import { Matrix4 } from '../../js/src/math/Matrix4.ts';
import { Quaternion } from '../../js/src/math/Quaternion.ts';
import { Vector2 } from '../../js/src/math/Vector2.ts';
import { Vector3 } from '../../js/src/math/Vector3.ts';
import { Vector4 } from '../../js/src/math/Vector4.ts';
import { Box2 } from '../../js/src/math/Box2.ts';
import { Box3 } from '../../js/src/math/Box3.ts';
import { Cylindrical } from '../../js/src/math/Cylindrical.ts';
import { Frustum } from '../../js/src/math/Frustum.ts';
import { FrustumArray } from '../../js/src/math/FrustumArray.ts';
import { Interpolant } from '../../js/src/math/Interpolant.ts';
import { BezierInterpolant } from '../../js/src/math/interpolants/BezierInterpolant.ts';
import { CubicInterpolant } from '../../js/src/math/interpolants/CubicInterpolant.ts';
import { DiscreteInterpolant } from '../../js/src/math/interpolants/DiscreteInterpolant.ts';
import { LinearInterpolant } from '../../js/src/math/interpolants/LinearInterpolant.ts';
import { QuaternionLinearInterpolant } from '../../js/src/math/interpolants/QuaternionLinearInterpolant.ts';
import { Line3 } from '../../js/src/math/Line3.ts';
import { Plane } from '../../js/src/math/Plane.ts';
import { Ray } from '../../js/src/math/Ray.ts';
import { Sphere } from '../../js/src/math/Sphere.ts';
import { Spherical } from '../../js/src/math/Spherical.ts';
import { SphericalHarmonics3 } from '../../js/src/math/SphericalHarmonics3.ts';
import { Triangle } from '../../js/src/math/Triangle.ts';

import { EventDispatcher } from '../../js/src/core/EventDispatcher.ts';
import { Layers } from '../../js/src/core/Layers.ts';
import { Clock } from '../../js/src/core/Clock.ts';
import { Timer } from '../../js/src/core/Timer.ts';
import { Object3D } from '../../js/src/core/Object3D.ts';
import * as GEOMETRY_CORE from './geometry-classes.ts';
import { Group } from '../../js/src/objects/Group.ts';
import { Scene } from '../../js/src/scenes/Scene.ts';
import { Camera } from '../../js/src/cameras/Camera.ts';
import { PerspectiveCamera } from '../../js/src/cameras/PerspectiveCamera.ts';
import { OrthographicCamera } from '../../js/src/cameras/OrthographicCamera.ts';
import { ArrayCamera } from '../../js/src/cameras/ArrayCamera.ts';
import { StereoCamera } from '../../js/src/cameras/StereoCamera.ts';
import { Light } from '../../js/src/lights/Light.ts';
import { AmbientLight } from '../../js/src/lights/AmbientLight.ts';
import { DirectionalLight } from '../../js/src/lights/DirectionalLight.ts';
import { HemisphereLight } from '../../js/src/lights/HemisphereLight.ts';
import { PointLight } from '../../js/src/lights/PointLight.ts';
import { SpotLight } from '../../js/src/lights/SpotLight.ts';
import { RectAreaLight } from '../../js/src/lights/RectAreaLight.ts';
import { LightProbe } from '../../js/src/lights/LightProbe.ts';
import { LightShadow } from '../../js/src/lights/LightShadow.ts';
import { DirectionalLightShadow } from '../../js/src/lights/DirectionalLightShadow.ts';
import { SpotLightShadow } from '../../js/src/lights/SpotLightShadow.ts';
import { PointLightShadow } from '../../js/src/lights/PointLightShadow.ts';
import { Controls } from '../../js/src/extras/Controls.ts';
import { DataUtils } from '../../js/src/extras/DataUtils.ts';
import { Earcut } from '../../js/src/extras/Earcut.ts';
import { ShapeUtils } from '../../js/src/extras/ShapeUtils.ts';
import { TextureUtils } from '../../js/src/extras/TextureUtils.ts';
import { Curve } from '../../js/src/extras/core/Curve.ts';
import { CurvePath } from '../../js/src/extras/core/CurvePath.ts';
import { Path } from '../../js/src/extras/core/Path.ts';
import { Shape } from '../../js/src/extras/core/Shape.ts';
import { ShapePath } from '../../js/src/extras/core/ShapePath.ts';
import { ArcCurve } from '../../js/src/extras/curves/ArcCurve.ts';
import { CatmullRomCurve3 } from '../../js/src/extras/curves/CatmullRomCurve3.ts';
import { CubicBezierCurve } from '../../js/src/extras/curves/CubicBezierCurve.ts';
import { CubicBezierCurve3 } from '../../js/src/extras/curves/CubicBezierCurve3.ts';
import { EllipseCurve } from '../../js/src/extras/curves/EllipseCurve.ts';
import { LineCurve } from '../../js/src/extras/curves/LineCurve.ts';
import { LineCurve3 } from '../../js/src/extras/curves/LineCurve3.ts';
import { QuadraticBezierCurve } from '../../js/src/extras/curves/QuadraticBezierCurve.ts';
import { QuadraticBezierCurve3 } from '../../js/src/extras/curves/QuadraticBezierCurve3.ts';
import { SplineCurve } from '../../js/src/extras/curves/SplineCurve.ts';
import { AnimationClip } from '../../js/src/animation/AnimationClip.ts';
import { AnimationUtils } from '../../js/src/animation/AnimationUtils.ts';
import { KeyframeTrack } from '../../js/src/animation/KeyframeTrack.ts';
import { BooleanKeyframeTrack } from '../../js/src/animation/tracks/BooleanKeyframeTrack.ts';
import { ColorKeyframeTrack } from '../../js/src/animation/tracks/ColorKeyframeTrack.ts';
import { NumberKeyframeTrack } from '../../js/src/animation/tracks/NumberKeyframeTrack.ts';
import { QuaternionKeyframeTrack } from '../../js/src/animation/tracks/QuaternionKeyframeTrack.ts';
import { StringKeyframeTrack } from '../../js/src/animation/tracks/StringKeyframeTrack.ts';
import { VectorKeyframeTrack } from '../../js/src/animation/tracks/VectorKeyframeTrack.ts';
import { ImageUtils } from '../../js/src/extras/ImageUtils.ts';
import { Texture } from '../../js/src/textures/Texture.ts';
import { TextureSource, Source } from '../../js/src/textures/TextureSource.ts';
import { CanvasTexture } from '../../js/src/textures/CanvasTexture.ts';
import { CompressedTexture } from '../../js/src/textures/CompressedTexture.ts';
import { CompressedArrayTexture } from '../../js/src/textures/CompressedArrayTexture.ts';
import { CompressedCubeTexture } from '../../js/src/textures/CompressedCubeTexture.ts';
import { CubeTexture } from '../../js/src/textures/CubeTexture.ts';
import { CubeDepthTexture } from '../../js/src/textures/CubeDepthTexture.ts';
import { Data3DTexture } from '../../js/src/textures/Data3DTexture.ts';
import { DataArrayTexture } from '../../js/src/textures/DataArrayTexture.ts';
import { DataTexture } from '../../js/src/textures/DataTexture.ts';
import { DepthTexture } from '../../js/src/textures/DepthTexture.ts';
import { ExternalTexture } from '../../js/src/textures/ExternalTexture.ts';
import { FramebufferTexture } from '../../js/src/textures/FramebufferTexture.ts';
import { HTMLTexture } from '../../js/src/textures/HTMLTexture.ts';
import { VideoTexture } from '../../js/src/textures/VideoTexture.ts';
import { VideoFrameTexture } from '../../js/src/textures/VideoFrameTexture.ts';
import { Uniform } from '../../js/src/core/Uniform.ts';
import { UniformsGroup } from '../../js/src/core/UniformsGroup.ts';
import { RenderTarget } from '../../js/src/core/RenderTarget.ts';
import { RenderTarget3D } from '../../js/src/core/RenderTarget3D.ts';
import { WebGLRenderTarget } from '../../js/src/renderers/WebGLRenderTarget.ts';
import { WebGL3DRenderTarget } from '../../js/src/renderers/WebGL3DRenderTarget.ts';
import { WebGLArrayRenderTarget } from '../../js/src/renderers/WebGLArrayRenderTarget.ts';
import * as LOCUS_UNIFORMS_FNS from '../../js/src/renderers/shaders/UniformsUtils.ts';
import { Fog } from '../../js/src/scenes/Fog.ts';
import { LoadingManager, DefaultLoadingManager } from '../../js/src/loaders/LoadingManager.ts';
import { Loader } from '../../js/src/loaders/Loader.ts';
import { Cache } from '../../js/src/loaders/Cache.ts';
import { LoaderUtils } from '../../js/src/loaders/LoaderUtils.ts';
import { FileLoader } from '../../js/src/loaders/FileLoader.ts';
import { ImageLoader } from '../../js/src/loaders/ImageLoader.ts';
import { ImageBitmapLoader } from '../../js/src/loaders/ImageBitmapLoader.ts';
import { TextureLoader } from '../../js/src/loaders/TextureLoader.ts';
import { CubeTextureLoader } from '../../js/src/loaders/CubeTextureLoader.ts';
import { DataTextureLoader } from '../../js/src/loaders/DataTextureLoader.ts';
import { CompressedTextureLoader } from '../../js/src/loaders/CompressedTextureLoader.ts';
import { AnimationLoader } from '../../js/src/loaders/AnimationLoader.ts';
import { AudioLoader } from '../../js/src/loaders/AudioLoader.ts';
import { AudioContext } from '../../js/src/audio/AudioContext.ts';
import { Audio } from '../../js/src/audio/Audio.ts';
import { AudioAnalyser } from '../../js/src/audio/AudioAnalyser.ts';
import { AudioListener } from '../../js/src/audio/AudioListener.ts';
import { PositionalAudio } from '../../js/src/audio/PositionalAudio.ts';
import { AnimationAction } from '../../js/src/animation/AnimationAction.ts';
import { AnimationMixer } from '../../js/src/animation/AnimationMixer.ts';
import { AnimationObjectGroup } from '../../js/src/animation/AnimationObjectGroup.ts';
import { PropertyBinding } from '../../js/src/animation/PropertyBinding.ts';
import { PropertyMixer } from '../../js/src/animation/PropertyMixer.ts';
import { Material } from '../../js/src/materials/Material.ts';
import { MeshBasicMaterial } from '../../js/src/materials/MeshBasicMaterial.ts';
import { MeshLambertMaterial } from '../../js/src/materials/MeshLambertMaterial.ts';
import { MeshPhongMaterial } from '../../js/src/materials/MeshPhongMaterial.ts';
import { MeshStandardMaterial } from '../../js/src/materials/MeshStandardMaterial.ts';
import { MeshPhysicalMaterial } from '../../js/src/materials/MeshPhysicalMaterial.ts';
import { MeshToonMaterial } from '../../js/src/materials/MeshToonMaterial.ts';
import { MeshNormalMaterial } from '../../js/src/materials/MeshNormalMaterial.ts';
import { MeshMatcapMaterial } from '../../js/src/materials/MeshMatcapMaterial.ts';
import { MeshDepthMaterial } from '../../js/src/materials/MeshDepthMaterial.ts';
import { MeshDistanceMaterial } from '../../js/src/materials/MeshDistanceMaterial.ts';
import { LineBasicMaterial } from '../../js/src/materials/LineBasicMaterial.ts';
import { LineDashedMaterial } from '../../js/src/materials/LineDashedMaterial.ts';
import { PointsMaterial } from '../../js/src/materials/PointsMaterial.ts';
import { SpriteMaterial } from '../../js/src/materials/SpriteMaterial.ts';
import { ShadowMaterial } from '../../js/src/materials/ShadowMaterial.ts';
import { ShaderMaterial } from '../../js/src/materials/ShaderMaterial.ts';
import { RawShaderMaterial } from '../../js/src/materials/RawShaderMaterial.ts';
import { FogExp2 } from '../../js/src/scenes/FogExp2.ts';
import { DOM_KINDS, FakePaintParent, makeDom } from './fake-dom.ts';
import type { DomKind } from './fake-dom.ts';

type Ctor = new (...args: unknown[]) => Record<string, unknown>;
export interface Lib {
  Vector2: Ctor; Vector3: Ctor; Vector4: Ctor; Matrix2: Ctor; Matrix3: Ctor; Matrix4: Ctor;
  Quaternion: Ctor; Euler: Ctor; Color: Ctor;
  Box2: Ctor; Box3: Ctor; Sphere: Ctor; Plane: Ctor; Ray: Ctor; Line3: Ctor; Triangle: Ctor; Frustum: Ctor; FrustumArray: Ctor;
  Spherical: Ctor; Cylindrical: Ctor; SphericalHarmonics3: Ctor;
  Interpolant: Ctor; LinearInterpolant: Ctor; DiscreteInterpolant: Ctor; CubicInterpolant: Ctor; QuaternionLinearInterpolant: Ctor; BezierInterpolant: Ctor;
  EventDispatcher: Ctor; Layers: Ctor; Clock: Ctor; Timer: Ctor; Controls: Ctor; DataUtils: Ctor; Earcut: Ctor; ShapeUtils: Ctor; TextureUtils: Ctor; Curve: Ctor; CurvePath: Ctor; Path: Ctor; Shape: Ctor; ShapePath: Ctor; ArcCurve: Ctor; CatmullRomCurve3: Ctor; CubicBezierCurve: Ctor; CubicBezierCurve3: Ctor; EllipseCurve: Ctor; LineCurve: Ctor; LineCurve3: Ctor; QuadraticBezierCurve: Ctor; QuadraticBezierCurve3: Ctor; SplineCurve: Ctor; AnimationClip: Ctor; AnimationUtils: Ctor; KeyframeTrack: Ctor; BooleanKeyframeTrack: Ctor; ColorKeyframeTrack: Ctor; NumberKeyframeTrack: Ctor; QuaternionKeyframeTrack: Ctor; StringKeyframeTrack: Ctor; VectorKeyframeTrack: Ctor;
  ImageUtils: Ctor; Texture: Ctor; TextureSource: Ctor; Source: Ctor; CanvasTexture: Ctor; CompressedTexture: Ctor; CompressedArrayTexture: Ctor; CompressedCubeTexture: Ctor; CubeTexture: Ctor; CubeDepthTexture: Ctor; Data3DTexture: Ctor; DataArrayTexture: Ctor; DataTexture: Ctor; DepthTexture: Ctor; ExternalTexture: Ctor; FramebufferTexture: Ctor; HTMLTexture: Ctor; VideoTexture: Ctor; VideoFrameTexture: Ctor;
  BufferAttribute: Ctor; Int8BufferAttribute: Ctor; Uint8BufferAttribute: Ctor; Uint8ClampedBufferAttribute: Ctor; Int16BufferAttribute: Ctor; Uint16BufferAttribute: Ctor; Int32BufferAttribute: Ctor; Uint32BufferAttribute: Ctor; Float16BufferAttribute: Ctor; Float32BufferAttribute: Ctor;
  InstancedBufferAttribute: Ctor; InterleavedBuffer: Ctor; InstancedInterleavedBuffer: Ctor; InterleavedBufferAttribute: Ctor; GLBufferAttribute: Ctor; BufferGeometry: Ctor; InstancedBufferGeometry: Ctor;
  Uniform: Ctor; UniformsGroup: Ctor; RenderTarget: Ctor; RenderTarget3D: Ctor; WebGLRenderTarget: Ctor; WebGL3DRenderTarget: Ctor; WebGLArrayRenderTarget: Ctor; UniformsUtils: Ctor; UniformsFns: Ctor; Fog: Ctor; FogExp2: Ctor;
  Camera: Ctor; PerspectiveCamera: Ctor; OrthographicCamera: Ctor; ArrayCamera: Ctor; StereoCamera: Ctor;
  Light: Ctor; AmbientLight: Ctor; DirectionalLight: Ctor; HemisphereLight: Ctor; PointLight: Ctor; SpotLight: Ctor; RectAreaLight: Ctor; LightProbe: Ctor; LightShadow: Ctor; DirectionalLightShadow: Ctor; SpotLightShadow: Ctor; PointLightShadow: Ctor;
  LoadingManager: Ctor; DefaultLoadingManager: Record<string, unknown>; Loader: Ctor; Cache: Record<string, unknown>; LoaderUtils: Ctor; FileLoader: Ctor; ImageLoader: Ctor; ImageBitmapLoader: Ctor; TextureLoader: Ctor; CubeTextureLoader: Ctor; DataTextureLoader: Ctor; CompressedTextureLoader: Ctor; AnimationLoader: Ctor; AudioLoader: Ctor; AudioContext: Ctor;
  PropertyBinding: Ctor; PropertyMixer: Ctor; AnimationObjectGroup: Ctor; AnimationAction: Ctor; AnimationMixer: Ctor; AudioListener: Ctor; Audio: Ctor; PositionalAudio: Ctor; AudioAnalyser: Ctor;
  Material: Ctor; MeshBasicMaterial: Ctor; MeshLambertMaterial: Ctor; MeshPhongMaterial: Ctor; MeshStandardMaterial: Ctor; MeshPhysicalMaterial: Ctor; MeshToonMaterial: Ctor; MeshNormalMaterial: Ctor; MeshMatcapMaterial: Ctor; MeshDepthMaterial: Ctor; MeshDistanceMaterial: Ctor; LineBasicMaterial: Ctor; LineDashedMaterial: Ctor; PointsMaterial: Ctor; SpriteMaterial: Ctor; ShadowMaterial: Ctor; ShaderMaterial: Ctor; RawShaderMaterial: Ctor;
  ColorManagement: { enabled: boolean };
  MathUtils: Record<string, unknown>;
}

/** The four helper functions of a UniformsUtils module, as one plain table (a module namespace would also snapshot its other exports). */
const uniformFns = (m: Record<string, unknown>) => ({ cloneUniforms: m.cloneUniforms, mergeUniforms: m.mergeUniforms, cloneUniformsGroups: m.cloneUniformsGroups, getUnlitUniformColorSpace: m.getUnlitUniformColorSpace });

export const LOCUS = {
  Vector2, Vector3, Vector4, Matrix2, Matrix3, Matrix4, Quaternion, Euler, Color, ColorManagement, MathUtils,
  Box2, Box3, Sphere, Plane, Ray, Line3, Triangle, Frustum, FrustumArray, Spherical, Cylindrical, SphericalHarmonics3,
  Interpolant, LinearInterpolant, DiscreteInterpolant, CubicInterpolant, QuaternionLinearInterpolant, BezierInterpolant,
  EventDispatcher, Layers, Clock, Timer, Object3D, Group, Scene, Controls, DataUtils, Earcut, ShapeUtils, TextureUtils, Curve, CurvePath, Path, Shape, ShapePath, ArcCurve, CatmullRomCurve3, CubicBezierCurve, CubicBezierCurve3, EllipseCurve, LineCurve, LineCurve3, QuadraticBezierCurve, QuadraticBezierCurve3, SplineCurve, AnimationClip, AnimationUtils, KeyframeTrack, BooleanKeyframeTrack, ColorKeyframeTrack, NumberKeyframeTrack, QuaternionKeyframeTrack, StringKeyframeTrack, VectorKeyframeTrack,
  ImageUtils, Texture, TextureSource, Source, CanvasTexture, CompressedTexture, CompressedArrayTexture, CompressedCubeTexture, CubeTexture, CubeDepthTexture, Data3DTexture, DataArrayTexture, DataTexture, DepthTexture, ExternalTexture, FramebufferTexture, HTMLTexture, VideoTexture, VideoFrameTexture,
  ...GEOMETRY_CORE,
  Uniform, UniformsGroup, RenderTarget, RenderTarget3D, WebGLRenderTarget, WebGL3DRenderTarget, WebGLArrayRenderTarget, Fog, FogExp2,
  Camera, PerspectiveCamera, OrthographicCamera, ArrayCamera, StereoCamera,
  Light, AmbientLight, DirectionalLight, HemisphereLight, PointLight, SpotLight, RectAreaLight, LightProbe, LightShadow, DirectionalLightShadow, SpotLightShadow, PointLightShadow,
  LoadingManager, DefaultLoadingManager, Loader, Cache, LoaderUtils, FileLoader, ImageLoader, ImageBitmapLoader, TextureLoader, CubeTextureLoader, DataTextureLoader, CompressedTextureLoader, AnimationLoader, AudioLoader, AudioContext,
  PropertyBinding, PropertyMixer, AnimationObjectGroup, AnimationAction, AnimationMixer, AudioListener, Audio, PositionalAudio, AudioAnalyser,
  Material, MeshBasicMaterial, MeshLambertMaterial, MeshPhongMaterial, MeshStandardMaterial, MeshPhysicalMaterial, MeshToonMaterial, MeshNormalMaterial, MeshMatcapMaterial, MeshDepthMaterial, MeshDistanceMaterial, LineBasicMaterial, LineDashedMaterial, PointsMaterial, SpriteMaterial, ShadowMaterial, ShaderMaterial, RawShaderMaterial,
  UniformsUtils: LOCUS_UNIFORMS_FNS.UniformsUtils, UniformsFns: uniformFns(LOCUS_UNIFORMS_FNS),
} as unknown as Lib;
// three exports its shadow classes only as types: take them from instances of the real build (the same module graph).
const REAL_SHADOWS = {
  DirectionalLightShadow: new THREE.DirectionalLight().shadow.constructor,
  SpotLightShadow: new THREE.SpotLight().shadow.constructor,
  PointLightShadow: new THREE.PointLight().shadow.constructor,
};
export const REAL = { ...THREE, Earcut: REAL_EARCUT, UniformsFns: uniformFns(REAL_UNIFORMS_FNS), ...REAL_SHADOWS } as unknown as Lib;

// three's own module initialisation has already created some texture sources, textures and uniform groups, so its id counters start above 0.
// Advance whichever side is behind until both hand out the same next id, so `id` can be compared directly. Textures first: creating one
// also creates a source, so the source counters are aligned last.
for (const name of ['Texture', 'TextureSource', 'UniformsGroup', 'Material'] as const) {
  let theirs = new (REAL[name] as Ctor)().id as number;
  let mine = new (LOCUS[name] as Ctor)().id as number;
  while (mine < theirs) mine = new (LOCUS[name] as Ctor)().id as number;
  while (theirs < mine) theirs = new (REAL[name] as Ctor)().id as number;
}

// ---------------------------------------------------------------- random

export class Rng {
  #s: number;
  constructor(seed: number) { this.#s = seed >>> 0; }
  next(): number {
    let t = (this.#s += 0x6d2b79f5);
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  }
  int(lo: number, hi: number): number { return lo + Math.floor(this.next() * (hi - lo + 1)); }
  pick<T>(items: readonly T[]): T { return items[this.int(0, items.length - 1)]!; }
  chance(p: number): boolean { return this.next() < p; }
}

const SPECIAL = [0, -0, 1, -1, 0.5, Math.PI, 1e-9, 1e9, Number.EPSILON, 255, 256, 0.04045, 0.0031308];
const WILD = [NaN, Infinity, -Infinity];
/** EventDispatcher's argument-kind signatures, shared by every differential subject that extends it. */
export const LISTENER_METHODS = { addEventListener: 'dtype listener', hasEventListener: 'dtype listener', removeEventListener: 'dtype listener', dispatchEvent: 'devt' };

/** Signature of `n` number arguments. */
export const nums = (n: number): string => Array(n).fill('n').join(' ');

export const num = (r: Rng, lo = -10, hi = 10): number => {
  const c = r.next();
  if (c < 0.1) return r.pick(SPECIAL);
  if (c < 0.12) return r.pick(WILD);
  if (c < 0.4) return r.int(lo, hi);
  return lo + r.next() * (hi - lo);
};

// ---------------------------------------------------------------- argument specs

/** Plain data describing one argument; `build` turns it into the lib's own object so both libs get equal inputs. */
export type Spec =
  | { k: 'val'; v: unknown }
  | { k: 'obj'; cls: string; d: number[]; order?: string }
  | { k: 'arr'; d: unknown[]; f32?: boolean }
  | { k: 'attr'; d: number[]; size: number }
  | { k: 'plain'; d: Record<string, number | string> }
  | { k: 'cam'; d: number[][] }
  | { k: 'ta'; ctor: string }
  | { k: 'make'; cls: string; d: number[] }
  | { k: 'list'; cls: string; ds: number[][] }
  | { k: 'o3'; tree: Node3 }
  | { k: 'acam'; cams: CamData[]; into?: boolean }
  | { k: 'interp'; cls: string; pp: number[]; vals: number[]; size: number; f64: boolean }
  | { k: 'json'; v: unknown }
  | { k: 'listener'; id: number }
  | { k: 'doc'; hidden: boolean | undefined }
  | { k: 'tex'; w: number | null; h: number; rep: number[]; off: number[] }
  | { k: 'mlist'; cls: string; ds: number[][]; holder?: 'obj' | 'geo' }
  | { k: 'llist'; cls: string; dss: number[][][] }
  | { k: 'jkeys'; keys: { time: number; value?: number | number[] | { vec: number[] } }[] }
  | { k: 'dom'; kind: DomKind; w: number; h: number }
  | { k: 'tvals'; e: [string, unknown][] }
  | { k: 'slot'; slot: string; make: Spec }
  | { k: 'meta' }
  | { k: 'uval'; v: UVal }
  | { k: 'unifs'; u: Record<string, Record<string, UVal>> }
  | { k: 'unifslist'; us: Record<string, Record<string, UVal>>[] }
  | { k: 'ugroup'; name: string; usage: number; entries: (UVal | UVal[])[] }
  | { k: 'ugroups'; gs: Extract<Spec, { k: 'ugroup' }>[] }
  | { k: 'uniform'; v: UVal }
  | { k: 'rend'; rt: 'none' | 'plain' | 'xr' | 'xrfalse'; outputCs: string; rtCs: string }
  | { k: 'tval'; v: unknown }
  | { k: 'ctor'; cls: string; args: Spec[] };

/** A uniform value: a primitive, a three math object (built from numbers), a texture, or an array of them. */
export type UVal =
  | { t: 'prim'; v: number | boolean | string | null }
  | { t: 'obj'; cls: 'v2' | 'v3' | 'v4' | 'q' | 'col' | 'm3' | 'm4'; d: number[] }
  | { t: 'tex'; rt: boolean; mapping: number }
  | { t: 'arr'; d: number[] }
  | { t: 'objs'; cls: 'v2' | 'v3' | 'col'; ds: number[][] };

/** Plain description of an Object3D tree handed to both libraries as real three objects (structural-contract test). */
export interface Node3 {
  type: 'group' | 'mesh' | 'instanced' | 'points' | 'line' | 'sprite' | 'batched';
  geo: 'box' | 'sphere' | 'none';
  size: number[]; pos: number[]; rot: number[]; scale: number[];
  precompute: boolean; updateWorld: boolean;
  kids: Node3[];
}
export interface CamData { fov: number; aspect: number; near: number; far: number; pos: number[]; rot: number[]; gpu: boolean; rev: boolean }

const ORDERS = ['XYZ', 'YXZ', 'ZXY', 'ZYX', 'YZX', 'XZY'];
const PROPER = ['XYX', 'YZY', 'ZXZ', 'XZX', 'YXY', 'ZYZ'];
const SPACES = ['srgb', 'srgb-linear', ''];
const STYLES = ['red', 'RED', 'rebeccapurple', 'notacolor', '#f80', '#ff8800', '#12', '#12345', 'rgb(255,0,0)', 'rgb( 10 , 20 , 30 )',
  'rgba(255,0,0,0.5)', 'rgb(100%,50%,0%)', 'rgba(100%,0%,0%,0.5)', 'hsl(120,50%,50%)', 'hsla(120,50%,50%,0.5)', 'hsl(-120,50%,50%)',
  'foo(1,2,3)', 'rgb(1,2)', 'transparent', '', 'rgb(300,300,300)'];
const COMP: Record<string, number> = { v2: 2, v3: 3, v4: 4, q: 4, e: 3, m2: 4, m3: 9, m4: 16, c: 3 };

const objSpec = (r: Rng, cls: string): Spec => {
  const n = COMP[cls]!;
  const d = Array.from({ length: n }, () => num(r));
  if (cls === 'c') for (let i = 0; i < 3; i++) if (r.chance(0.8)) d[i] = r.next();
  if (cls === 'q' && r.chance(0.6)) { // mostly well-formed rotations so branchy code is exercised
    const len = Math.hypot(...d) || 1;
    for (let i = 0; i < 4; i++) d[i] = d[i]! / len;
  }
  if (cls === 'm4' && r.chance(0.35)) { // affine-ish rotation/scale/translation matrices exercise decompose & friends
    const m = new THREE.Matrix4().compose(
      new THREE.Vector3(num(r), num(r), num(r)),
      new THREE.Quaternion(r.next() - 0.5, r.next() - 0.5, r.next() - 0.5, r.next() - 0.5).normalize(),
      new THREE.Vector3(0.5 + r.next() * 2, 0.5 + r.next() * 2, 0.5 + r.next() * 2));
    return { k: 'obj', cls, d: [...m.elements] };
  }
  if (cls === 'm3' && r.chance(0.35)) {
    const m = new THREE.Matrix3().setFromMatrix4(new THREE.Matrix4().makeRotationFromEuler(new THREE.Euler(num(r), num(r), num(r))));
    return { k: 'obj', cls, d: [...m.elements] };
  }
  return { k: 'obj', cls, d, ...(cls === 'e' ? { order: r.pick(ORDERS) } : {}) };
};


// ---------------------------------------------------------------- bounds / geometry shapes (Box, Sphere, Plane, Ray, ...)

// Generators for the extras / animation / core classes (filled in the section below); consulted first by makeData.
const EXTRA_DATA: Record<string, (r: Rng) => number[]> = {};

/** Number of numbers each `make` class consumes, and the recipe turning them into the lib's own object. */
const MAKE_SIZE: Record<string, number> = {
  Box2: 4, Box3: 6, Sphere: 4, Plane: 4, Ray: 6, Line3: 6, Triangle: 9, Frustum: 24, Spherical: 3, Cylindrical: 3, SphericalHarmonics3: 27,
};
export const MAKE: Record<string, (lib: Lib, d: number[]) => unknown> = {
  Box2: (l, d) => new l.Box2(new l.Vector2(d[0], d[1]), new l.Vector2(d[2], d[3])),
  Box3: (l, d) => new l.Box3(new l.Vector3(d[0], d[1], d[2]), new l.Vector3(d[3], d[4], d[5])),
  Sphere: (l, d) => new l.Sphere(new l.Vector3(d[0], d[1], d[2]), d[3]),
  Plane: (l, d) => new l.Plane(new l.Vector3(d[0], d[1], d[2]), d[3]),
  Ray: (l, d) => new l.Ray(new l.Vector3(d[0], d[1], d[2]), new l.Vector3(d[3], d[4], d[5])),
  Line3: (l, d) => new l.Line3(new l.Vector3(d[0], d[1], d[2]), new l.Vector3(d[3], d[4], d[5])),
  Triangle: (l, d) => new l.Triangle(new l.Vector3(d[0], d[1], d[2]), new l.Vector3(d[3], d[4], d[5]), new l.Vector3(d[6], d[7], d[8])),
  Frustum: (l, d) => new l.Frustum(...[0, 1, 2, 3, 4, 5].map((i) => new l.Plane(new l.Vector3(d[4 * i], d[4 * i + 1], d[4 * i + 2]), d[4 * i + 3]))),
  Spherical: (l, d) => new l.Spherical(d[0], d[1], d[2]),
  Cylindrical: (l, d) => new l.Cylindrical(d[0], d[1], d[2]),
  SphericalHarmonics3: (l, d) => {
    const sh = new l.SphericalHarmonics3();
    (sh.coefficients as { set(x: number, y: number, z: number): unknown }[]).forEach((c, i) => c.set(d[3 * i]!, d[3 * i + 1]!, d[3 * i + 2]!));
    return sh;
  },
};

export const unit3 = (r: Rng): number[] => {
  const d = [num(r), num(r), num(r)];
  const len = Math.hypot(...d) || 1;
  return d.map((x) => x / len);
};
export const small = (r: Rng): number => (r.chance(0.1) ? num(r) : r.int(-6, 6) + (r.chance(0.5) ? r.next() : 0));

const makeData = (r: Rng, cls: string): number[] => {
  const extra = EXTRA_DATA[cls];
  if (extra) return extra(r);
  const n = MAKE_SIZE[cls]!;
  switch (cls) {
    case 'Box2': case 'Box3': { // mostly well-formed (min <= max) so the interesting branches run; sometimes inverted/empty/NaN
      const dim = n / 2;
      const lo = Array.from({ length: dim }, () => small(r));
      const hi = lo.map((x) => x + (r.chance(0.1) ? num(r) : r.next() * 6));
      return r.chance(0.8) ? [...lo, ...hi] : Array.from({ length: n }, () => num(r));
    }
    case 'Sphere': return [small(r), small(r), small(r), r.chance(0.15) ? r.pick([-1, 0, NaN, -0]) : r.next() * 5];
    case 'Plane': return r.chance(0.7) ? [...unit3(r), small(r)] : Array.from({ length: 4 }, () => num(r));
    case 'Ray': return r.chance(0.7) ? [small(r), small(r), small(r), ...unit3(r)] : Array.from({ length: 6 }, () => num(r));
    case 'Line3': case 'Triangle': return Array.from({ length: n }, () => (r.chance(0.9) ? small(r) : num(r)));
    case 'Frustum': {
      if (r.chance(0.2)) return Array.from({ length: 24 }, () => num(r));
      const cam = new THREE.PerspectiveCamera(10 + r.next() * 100, 0.5 + r.next() * 2, 0.1 + r.next(), 5 + r.next() * 100);
      cam.position.set(small(r), small(r), small(r));
      cam.rotation.set(r.next() * 3, r.next() * 3, r.next() * 3);
      cam.updateMatrixWorld(true);
      const f = new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse));
      return f.planes.flatMap((p) => [p.normal.x, p.normal.y, p.normal.z, p.constant]);
    }
    default: return Array.from({ length: n }, () => (r.chance(0.9) ? small(r) : num(r)));
  }
};
const makeSpec = (cls: string) => (r: Rng): Spec => ({ k: 'make', cls, d: makeData(r, cls) });

const node3 = (r: Rng, depth: number): Node3 => ({
  type: depth === 0 ? r.pick(['group', 'mesh', 'mesh', 'instanced', 'batched'] as const) : r.pick(['group', 'mesh', 'mesh', 'instanced', 'points', 'line', 'sprite', 'batched'] as const),
  geo: r.pick(['box', 'sphere', 'none'] as const),
  size: [0.1 + r.next() * 3, 0.1 + r.next() * 3, 0.1 + r.next() * 3],
  pos: [small(r), small(r), small(r)], rot: [r.next() * 6 - 3, r.next() * 6 - 3, r.next() * 6 - 3], scale: [0.2 + r.next() * 3, 0.2 + r.next() * 3, 0.2 + r.next() * 3],
  precompute: r.chance(0.4), updateWorld: r.chance(0.5),
  kids: depth >= 2 ? [] : Array.from({ length: r.int(0, 2) }, () => node3(r, depth + 1)),
});
const camData = (r: Rng): CamData => ({
  fov: 20 + r.next() * 80, aspect: 0.5 + r.next() * 2, near: 0.1 + r.next(), far: 5 + r.next() * 50,
  pos: [small(r), small(r), small(r)], rot: [r.next() * 3, r.next() * 3, r.next() * 3], gpu: r.chance(0.4), rev: r.chance(0.3),
});

const POINTS = (r: Rng): number[][] => Array.from({ length: r.int(0, 6) }, () => Array.from({ length: 3 }, () => (r.chance(0.9) ? small(r) : num(r))));

/** Interpolant fixture: increasing parameter positions (mostly integers so exact-hit branches run) and sample values. */
const interpSpec = (cls: string) => (r: Rng): Spec => {
  const size = cls === 'QuaternionLinearInterpolant' ? 4 : r.int(1, 3);
  const n = r.int(2, 6);
  const pp = [r.int(-2, 2)];
  for (let i = 1; i < n; i++) pp.push(pp[i - 1]! + (r.chance(0.7) ? r.int(1, 2) : 0.1 + r.next() * 2));
  const vals = Array.from({ length: n * size }, () => (r.chance(0.9) ? small(r) : num(r)));
  return { k: 'interp', cls, pp, vals, size, f64: r.chance(0.4) };
};

// ---------------------------------------------------------------- core / extras / animation fixtures

const LISTENERS = new WeakMap<Lib, Map<number, (this: unknown, e: Record<string, unknown>) => void>>();
/** One stable listener function per (lib, id): it records itself on the event; odd ids also remove themselves while dispatching. */
function listenerFor(lib: Lib, id: number): (this: unknown, e: Record<string, unknown>) => void {
  let byId = LISTENERS.get(lib);
  if (!byId) LISTENERS.set(lib, (byId = new Map()));
  let fn = byId.get(id);
  if (!fn) {
    fn = function (this: unknown, event) {
      ((event.hits ??= []) as string[]).push(`${id}:${this === event.target}`);
      if (id % 2 === 1) (this as { removeEventListener(t: unknown, f: unknown): void }).removeEventListener(event.type, fn);
    };
    byId.set(id, fn);
  }
  return fn;
}

// Moderate magnitudes only: huge or infinite angles make EllipseCurve's delta-angle loops run (almost) forever in three itself.
const finite = (r: Rng): number => (r.chance(0.9) ? r.int(-6, 6) + (r.chance(0.5) ? r.next() : 0) : r.chance(0.1) ? NaN : r.pick([0, -0, 0.5, Math.PI, 1e-9, Number.EPSILON, 255, -256]));
const pts = (r: Rng, n: number, dim: number): number[] => Array.from({ length: n * dim }, () => (r.chance(0.92) ? small(r) : num(r)));

/** Path ops are 7-number chunks [op, a..f]; see applyOp. */
const OP_COUNT = 9;
const opChunk = (r: Rng): number[] => [r.int(0, OP_COUNT - 1), ...Array.from({ length: 6 }, () => finite(r))];
/** A closed polygon ring as moveTo/lineTo chunks (what ShapePath.toShapes classifies into outers and holes). */
const ringChunks = (r: Rng): number[] => {
  const cx = r.int(-3, 3), cy = r.int(-3, 3), rad = 0.5 + r.next() * 4, n = r.int(3, 6), sign = r.chance(0.5) ? 1 : -1;
  const out: number[] = [];
  for (let i = 0; i < n; i++) {
    const a = (sign * i * 2 * Math.PI) / n;
    out.push(i === 0 ? 0 : 1, cx + rad * Math.cos(a), cy + rad * Math.sin(a), 0, 0, 0, 0);
  }
  return out;
};
const pathOps = (r: Rng): number[] => {
  const chunks: number[] = [];
  const count = r.int(0, 3);
  for (let i = 0; i < count; i++) chunks.push(...(r.chance(0.6) ? ringChunks(r) : opChunk(r)));
  if (r.chance(0.5)) chunks.push(...opChunk(r));
  return [chunks.length / 7, ...chunks];
};

interface PathTarget {
  moveTo(x: number, y: number): unknown; lineTo(x: number, y: number): unknown; quadraticCurveTo(...a: number[]): unknown;
  bezierCurveTo(...a: number[]): unknown; splineThru(pts: unknown[]): unknown;
  absarc?(...a: unknown[]): unknown; arc?(...a: unknown[]): unknown; absellipse?(...a: unknown[]): unknown; ellipse?(...a: unknown[]): unknown;
}
/** Applies one op chunk to a Path / Shape / ShapePath (which only supports ops 0..4). */
function applyOp(l: Lib, t: PathTarget, c: number[], limited: boolean): void {
  const [op0, a, b, c2, d, e, f] = c as [number, number, number, number, number, number, number];
  const op = limited ? op0 % 5 : op0;
  switch (op) {
    case 0: t.moveTo(a, b); break;
    case 1: t.lineTo(a, b); break;
    case 2: t.quadraticCurveTo(a, b, c2, d); break;
    case 3: t.bezierCurveTo(a, b, c2, d, e, f); break;
    case 4: t.splineThru([new l.Vector2(a, b), new l.Vector2(c2, d), new l.Vector2(e, f)]); break;
    case 5: t.absarc!(a, b, c2, d, e, f > 0); break;
    case 6: t.arc!(a, b, c2, d, e, f > 0); break;
    case 7: t.absellipse!(a, b, c2, d, e, f, true, a); break;
    default: t.ellipse!(a, b, c2, d, e, f, false, 0.3);
  }
}
function applyOps(l: Lib, t: PathTarget, d: number[], pos: number, limited: boolean): number {
  const n = d[pos]!;
  for (let i = 0; i < n; i++) applyOp(l, t, d.slice(pos + 1 + 7 * i, pos + 8 + 7 * i), limited);
  return pos + 1 + 7 * n;
}

const TRACK_CLASSES = ['KeyframeTrack', 'NumberKeyframeTrack', 'VectorKeyframeTrack', 'ColorKeyframeTrack', 'QuaternionKeyframeTrack', 'BooleanKeyframeTrack', 'StringKeyframeTrack'];
/** Track block: [clsIdx, n, size, interp(0 = default), tangents(0/1), ...times(n), ...values(n*size), ...inT(2*n*size), ...outT(2*n*size)]. */
const trackBlock = (r: Rng, cls: string, classes = TRACK_CLASSES): number[] => {
  const size = cls === 'NumberKeyframeTrack' || cls === 'BooleanKeyframeTrack' || cls === 'StringKeyframeTrack' ? 1
    : cls === 'ColorKeyframeTrack' ? 3 : cls === 'QuaternionKeyframeTrack' ? 4 : cls === 'VectorKeyframeTrack' ? r.pick([2, 3]) : r.int(1, 3);
  const n = r.int(1, 6);
  const times: number[] = [r.chance(0.8) ? r.int(0, 2) : finite(r)];
  for (let i = 1; i < n; i++) times.push(r.chance(0.08) ? finite(r) : times[i - 1]! + (r.chance(0.7) ? r.int(0, 2) : 0.1 + r.next() * 2));
  const values = Array.from({ length: n * size }, () => (r.chance(0.7) ? r.int(0, 2) : r.chance(0.97) ? small(r) : num(r)));
  const tang = r.chance(0.3) ? 1 : 0;
  const tangents = tang ? Array.from({ length: 4 * n * size }, () => small(r)) : [];
  return [classes.indexOf(cls), n, size, r.chance(0.3) ? 0 : r.pick([2300, 2301, 2302, 2303, 2303, 2304]), tang, ...times, ...values, ...tangents];
};
/** Builds the track a block describes; returns it with the block length. `name` keeps matching tracks aligned across clips. */
function buildTrack(l: Lib, d: number[], pos: number, name: string, classes = TRACK_CLASSES): [unknown, number] {
  const [ci, n, size, interp, tang] = d.slice(pos, pos + 5) as [number, number, number, number, number];
  const cls = classes[ci]!;
  const times = d.slice(pos + 5, pos + 5 + n);
  const raw = d.slice(pos + 5 + n, pos + 5 + n + n * size);
  const values = cls === 'BooleanKeyframeTrack' ? raw.map((x) => x > 0) : cls === 'StringKeyframeTrack' ? raw.map((x) => `s${x}`) : raw;
  const track = new (l[cls as keyof Lib] as Ctor)(name, times, values, ...(interp ? [interp] : [])) as Record<string, unknown>;
  const tangStart = pos + 5 + n + n * size;
  if (tang) track.settings = { inTangents: Float32Array.from(d.slice(tangStart, tangStart + 2 * n * size)), outTangents: Float32Array.from(d.slice(tangStart + 2 * n * size, tangStart + 4 * n * size)) };
  return [track, 5 + n + n * size + (tang ? 4 * n * size : 0)];
}
const CLIP_TRACKS = ['NumberKeyframeTrack', 'VectorKeyframeTrack', 'QuaternionKeyframeTrack'];
/** Clip data: [blendMode, duration, ntracks, ...blocks]; track names repeat across clips so makeClipAdditive finds matches. */
const clipData = (r: Rng): number[] => {
  const nt = r.int(0, 3);
  const blocks: number[] = [];
  for (let i = 0; i < nt; i++) blocks.push(...trackBlock(r, r.pick(CLIP_TRACKS), CLIP_TRACKS));
  return [r.pick([2500, 2501]), r.chance(0.7) ? -1 : finite(r), nt, ...blocks];
};
function buildClip(l: Lib, d: number[]): unknown {
  const tracks: unknown[] = [];
  let pos = 3;
  for (let i = 0; i < d[2]!; i++) { const [t, len] = buildTrack(l, d, pos, `.t${i % 2}`, CLIP_TRACKS); tracks.push(t); pos += len; }
  return new l.AnimationClip(`clip${d[2]}`, d[1], tracks, d[0]);
}

export const EXTRA: Record<string, (r: Rng) => number[]> = {
  EventDispatcher: () => [],
  Layers: (r) => [r.chance(0.3) ? 1 : r.int(-(2 ** 31), 2 ** 31 - 1)],
  Clock: (r) => [r.chance(0.7) ? 1 : 0],
  Timer: () => [],
  Controls: (r) => [r.chance(0.5) ? 1 : 0],
  Curve: () => [],
  LineCurve: (r) => pts(r, 2, 2), LineCurve3: (r) => pts(r, 2, 3),
  QuadraticBezierCurve: (r) => pts(r, 3, 2), QuadraticBezierCurve3: (r) => pts(r, 3, 3),
  CubicBezierCurve: (r) => pts(r, 4, 2), CubicBezierCurve3: (r) => pts(r, 4, 3),
  EllipseCurve: (r) => [finite(r), finite(r), 0.1 + r.next() * 3, 0.1 + r.next() * 3, r.chance(0.2) ? NaN : r.next() * 7 - 1, r.chance(0.2) ? r.pick([0, 2 * Math.PI, -0]) : r.next() * 7, r.chance(0.5) ? 1 : 0, r.chance(0.5) ? 0 : r.next() * 3],
  ArcCurve: (r) => [finite(r), finite(r), 0.1 + r.next() * 3, r.next() * 7 - 1, r.chance(0.2) ? r.pick([0, 2 * Math.PI]) : r.next() * 7, r.chance(0.5) ? 1 : 0],
  SplineCurve: (r) => pts(r, r.chance(0.05) ? 0 : r.int(1, 6), 2),
  CatmullRomCurve3: (r) => [r.chance(0.5) ? 1 : 0, r.int(0, 3), 0.1 + r.next(), ...pts(r, r.chance(0.05) ? 0 : r.int(2, 6), 3)],
  CurvePath: (r) => { const n = r.int(0, 4); const out = [n]; for (let i = 0; i < n; i++) out.push(r.int(0, 4), ...Array.from({ length: 12 }, () => finite(r))); return out; },
  Path: (r) => pathOps(r),
  Shape: (r) => { const outer = pathOps(r); const holes = r.int(0, 2); const out = [...outer, holes]; for (let i = 0; i < holes; i++) out.push(...pathOps(r)); return out; },
  ShapePath: (r) => [r.int(0, 3), ...pathOps(r), ...(r.chance(0.5) ? ringChunks(r) : [])],
  KeyframeTrack: (r) => trackBlock(r, 'KeyframeTrack'), NumberKeyframeTrack: (r) => trackBlock(r, 'NumberKeyframeTrack'),
  VectorKeyframeTrack: (r) => trackBlock(r, 'VectorKeyframeTrack'), ColorKeyframeTrack: (r) => trackBlock(r, 'ColorKeyframeTrack'),
  QuaternionKeyframeTrack: (r) => trackBlock(r, 'QuaternionKeyframeTrack'), BooleanKeyframeTrack: (r) => trackBlock(r, 'BooleanKeyframeTrack'),
  StringKeyframeTrack: (r) => trackBlock(r, 'StringKeyframeTrack'),
  AnimationClip: clipData,
};
Object.assign(EXTRA_DATA, EXTRA);

const v2s = (l: Lib, d: number[], off: number, n: number) => Array.from({ length: n }, (_, i) => new l.Vector2(d[off + 2 * i], d[off + 2 * i + 1]));
const v3s = (l: Lib, d: number[], off: number, n: number) => Array.from({ length: n }, (_, i) => new l.Vector3(d[off + 3 * i], d[off + 3 * i + 1], d[off + 3 * i + 2]));
const CURVE_TYPES = ['centripetal', 'chordal', 'catmullrom', 'bogus'];
const SPLINE_CURVES = ['LineCurve', 'QuadraticBezierCurve', 'CubicBezierCurve', 'EllipseCurve', 'SplineCurve'];

Object.assign(MAKE, {
  EventDispatcher: (l: Lib) => new l.EventDispatcher(),
  Layers: (l: Lib, d: number[]) => { const o = new l.Layers(); o.mask = d[0]; return o; },
  Clock: (l: Lib, d: number[]) => new l.Clock(d[0] === 1),
  Timer: (l: Lib) => new l.Timer(),
  Controls: (l: Lib, d: number[]) => new l.Controls({}, d[0] === 1 ? {} : undefined),
  Curve: (l: Lib) => new l.Curve(),
  LineCurve: (l: Lib, d: number[]) => new l.LineCurve(...v2s(l, d, 0, 2)),
  LineCurve3: (l: Lib, d: number[]) => new l.LineCurve3(...v3s(l, d, 0, 2)),
  QuadraticBezierCurve: (l: Lib, d: number[]) => new l.QuadraticBezierCurve(...v2s(l, d, 0, 3)),
  QuadraticBezierCurve3: (l: Lib, d: number[]) => new l.QuadraticBezierCurve3(...v3s(l, d, 0, 3)),
  CubicBezierCurve: (l: Lib, d: number[]) => new l.CubicBezierCurve(...v2s(l, d, 0, 4)),
  CubicBezierCurve3: (l: Lib, d: number[]) => new l.CubicBezierCurve3(...v3s(l, d, 0, 4)),
  EllipseCurve: (l: Lib, d: number[]) => new l.EllipseCurve(d[0], d[1], d[2], d[3], d[4], d[5], d[6] === 1, d[7]),
  ArcCurve: (l: Lib, d: number[]) => new l.ArcCurve(d[0], d[1], d[2], d[3], d[4], d[5] === 1),
  SplineCurve: (l: Lib, d: number[]) => new l.SplineCurve(v2s(l, d, 0, d.length / 2)),
  CatmullRomCurve3: (l: Lib, d: number[]) => new l.CatmullRomCurve3(v3s(l, d, 3, (d.length - 3) / 3), d[0] === 1, CURVE_TYPES[d[1]!], d[2]),
  CurvePath: (l: Lib, d: number[]) => {
    const cp = new l.CurvePath() as unknown as { add(c: unknown): void };
    for (let i = 0; i < d[0]!; i++) cp.add(MAKE[SPLINE_CURVES[d[1 + 13 * i]!]!]!(l, d.slice(2 + 13 * i, 14 + 13 * i)));
    return cp;
  },
  Path: (l: Lib, d: number[]) => { const p = new l.Path(); applyOps(l, p as unknown as PathTarget, d, 0, false); return p; },
  Shape: (l: Lib, d: number[]) => {
    const sh = new l.Shape();
    let pos = applyOps(l, sh as unknown as PathTarget, d, 0, false);
    const holes = d[pos++]!;
    for (let i = 0; i < holes; i++) { const h = new l.Path(); pos = applyOps(l, h as unknown as PathTarget, d, pos, false); (sh.holes as unknown[]).push(h); }
    return sh;
  },
  ShapePath: (l: Lib, d: number[]) => {
    const sp = new l.ShapePath();
    const rule = [undefined, 'nonzero', 'evenodd', 'bogus'][d[0]!];
    if (rule !== undefined) (sp.userData as Record<string, unknown>).style = { fillRule: rule };
    // ShapePath needs a moveTo before any other segment, so the first chunk is forced to be one.
    const chunks = [...d.slice(2, 2 + 7 * d[1]!), ...d.slice(2 + 7 * d[1]!)];
    for (let i = 0; i + 6 < chunks.length; i += 7) applyOp(l, sp as unknown as PathTarget, i === 0 ? [0, ...chunks.slice(1, 7)] : chunks.slice(i, i + 7), true);
    return sp;
  },
  AnimationClip: buildClip,
});
for (const cls of TRACK_CLASSES) MAKE[cls] = (l: Lib, d: number[]) => buildTrack(l, d, 0, '.track', TRACK_CLASSES)[0];

export const maker = (cls: string) => (r: Rng): Spec => ({ k: 'make', cls, d: EXTRA[cls]!(r) });
/** A real-three `toJSON()` of a random `cls`, cloned per side (so a mutating fromJSON/parse cannot leak between libraries). */
const jsonOf = (cls: string, via: (o: { toJSON(): unknown }) => unknown = (o) => o.toJSON()) => (r: Rng): Spec => ({ k: 'json', v: via(MAKE[cls]!(REAL, EXTRA[cls]!(r)) as { toJSON(): unknown }) });
const flatPoly = (r: Rng): number[] => {
  const n = r.int(3, 10);
  return Array.from({ length: 2 * n }, () => (r.chance(0.15) ? r.pick([0, 1, 2]) : r.int(-4, 4) + (r.chance(0.5) ? r.next() : 0)));
};
const morphs = (named: boolean) => (r: Rng): Spec => {
  const n = r.int(0, 6);
  const base = r.pick(['walk', 'run', 'flamingo_fly']);
  return { k: 'json', v: Array.from({ length: n }, (_, i) => ({ name: named ? `${r.chance(0.8) ? base : 'idle'}_${String(i).padStart(3, '0')}` : `m${i}`, vertices: [] })) };
};
const numericConstants = (re: RegExp) => Object.entries(THREE).filter(([k, v]) => re.test(k) && typeof v === 'number').map(([, v]) => v as number);
const FORMATS = numericConstants(/Format$/);
const TYPES = numericConstants(/^(Unsigned\w+Type|ByteType|ShortType|IntType|FloatType|HalfFloatType)$/);
const EVENT_TYPES = ['a', 'b', 'c'];

type Gen = (r: Rng) => Spec;
export const val = (v: unknown): Spec => ({ k: 'val', v });
const arrOf = (r: Rng, len: number, f32 = false): Spec => ({ k: 'arr', d: Array.from({ length: len }, () => num(r)), f32 });
const attrOf = (r: Rng, size: number): Spec => ({ k: 'attr', d: Array.from({ length: size * 3 }, () => num(r)), size });

export const KINDS: Record<string, Gen> = {
  n: (r) => val(num(r)),
  p: (r) => val(r.chance(0.1) ? r.pick(SPECIAL) : 0.01 + r.next() * 10),
  u: (r) => val(r.chance(0.2) ? r.pick([-1, 0, 1, 0.9999999, -0.9999999]) : r.next() * 2 - 1),
  t: (r) => val(r.chance(0.3) ? r.pick([0, 1, 0.5, -0.5, 1.5]) : r.next()),
  ang: (r) => val(r.chance(0.2) ? r.pick(SPECIAL) : (r.next() - 0.5) * 8 * Math.PI),
  bool: (r) => val(r.chance(0.5)),
  off: (r) => val(r.int(0, 4)),
  idx2: (r) => val(r.chance(0.05) ? 2 : r.int(0, 1)),
  idx3: (r) => val(r.chance(0.05) ? 3 : r.int(0, 2)),
  idx4: (r) => val(r.chance(0.05) ? 4 : r.int(0, 3)),
  ai: (r) => val(r.int(0, 2)),
  ord: (r) => val(r.pick(ORDERS)),
  proper: (r) => val(r.chance(0.15) ? 'ABC' : r.pick(PROPER)),
  cs: (r) => val(r.pick(SPACES)),
  str: (r) => val(r.pick(STYLES)),
  cname: (r) => val(r.chance(0.2) ? 'nope' : r.pick(Object.keys(THREE.Color.NAMES))),
  hex: (r) => val(r.chance(0.2) ? r.pick([0, 0xffffff, 0x1000000, -1, 1.5, 0xff8000]) : r.int(0, 0xffffff)),
  csys: (r) => val(r.pick([THREE.WebGLCoordinateSystem, THREE.WebGPUCoordinateSystem])),
  v2: (r) => objSpec(r, 'v2'), v3: (r) => objSpec(r, 'v3'), v4: (r) => objSpec(r, 'v4'),
  q: (r) => objSpec(r, 'q'), e: (r) => objSpec(r, 'e'), m2: (r) => objSpec(r, 'm2'), m3: (r) => objSpec(r, 'm3'),
  m4: (r) => objSpec(r, 'm4'), c: (r) => objSpec(r, 'c'),
  arr: (r) => arrOf(r, r.chance(0.1) ? 3 : 24),
  tgt: (r) => ({ k: 'arr', d: r.chance(0.5) ? [] : Array.from({ length: 24 }, () => num(r)) }),
  f32: (r) => ({ k: 'arr', d: Array.from({ length: 24 }, () => num(r)), f32: true }),
  tuple: (r) => ({ k: 'arr', d: r.chance(0.5) ? [num(r), num(r), num(r)] : [num(r), num(r), num(r), r.pick(ORDERS)] }),
  attr2: (r) => attrOf(r, 2), attr3: (r) => attrOf(r, 3), attr4: (r) => attrOf(r, 4),
  hsl: (r) => ({ k: 'plain', d: { h: num(r), s: num(r), l: num(r) } }),
  rgb: (r) => ({ k: 'plain', d: { r: num(r), g: num(r), b: num(r) } }),
  sph: (r) => ({ k: 'plain', d: { radius: num(r), phi: num(r), theta: num(r) } }),
  cyl: (r) => ({ k: 'plain', d: { radius: num(r), theta: num(r), y: num(r) } }),
  cam: (r) => ({ k: 'cam', d: ['m4', 'm4', 'm4', 'm4'].map(() => (objSpec(r, 'm4') as { d: number[] }).d) }),
  b2: makeSpec('Box2'), b3: makeSpec('Box3'), sp: makeSpec('Sphere'), pl: makeSpec('Plane'), ray: makeSpec('Ray'), l3: makeSpec('Line3'),
  tri: makeSpec('Triangle'), fr: makeSpec('Frustum'), sph3: makeSpec('Spherical'), cyl3: makeSpec('Cylindrical'), sh3: makeSpec('SphericalHarmonics3'),
  v3a9: (r) => ({ k: 'list', cls: 'Vector3', ds: Array.from({ length: r.chance(0.1) ? 5 : 9 }, () => [num(r), num(r), num(r)]) }),
  v3a: (r) => ({ k: 'list', cls: 'Vector3', ds: POINTS(r) }),
  v3a2: (r) => ({ k: 'list', cls: 'Vector3', ds: POINTS(r).map((p) => p.slice(0, 3)).concat(r.chance(0.5) ? [] : [[0, 0, 0], [1, 1, 1], [2, 0, 1], [0, 3, 0], [1, 1, 4], [0, 0, 5]]) }),
  v2a: (r) => ({ k: 'list', cls: 'Vector2', ds: POINTS(r).map((p) => p.slice(0, 2)) }),
  o3: (r) => ({ k: 'o3', tree: node3(r, 0) }),
  spr: (r) => ({ k: 'o3', tree: { ...node3(r, 1), type: 'sprite', kids: [] } }),
  acam: (r) => ({ k: 'acam', cams: Array.from({ length: r.int(0, 3) }, () => camData(r)) }),
  fra: (r) => ({ k: 'acam', into: true, cams: Array.from({ length: r.int(0, 3) }, () => camData(r)) }),
  b3json: (r) => val({ min: [num(r), num(r), num(r)], max: [num(r), num(r), num(r)] }),
  spjson: (r) => val({ radius: num(r), center: [num(r), num(r), num(r)] }),
  pljson: (r) => val({ normal: [num(r), num(r), num(r)], constant: num(r) }),
  idx9: (r) => val(r.int(0, 9)),
  clampOpt: (r) => val(r.pick([true, false, undefined])),
  ii: (r) => val(r.int(-1, 7)),
  tpp: (r) => val(r.chance(0.5) ? r.int(-3, 10) : -3 + r.next() * 13),
  cubset: (r) => val({ endingStart: r.pick([2400, 2401, 2402]), endingEnd: r.pick([2400, 2401, 2402]) }),
  tang: (r) => ({ k: 'arr', d: Array.from({ length: 48 }, () => num(r, -3, 3)), f32: true }),
  tangn: (r) => (r.chance(0.2) ? val(null) : { k: 'arr', d: Array.from({ length: 48 }, () => num(r, -3, 3)), f32: true }),
  lin: interpSpec('LinearInterpolant'), dis: interpSpec('DiscreteInterpolant'), cub: interpSpec('CubicInterpolant'),
  qli: interpSpec('QuaternionLinearInterpolant'), bez: interpSpec('BezierInterpolant'), ipo: interpSpec('Interpolant'),
  ta: (r) => ({ k: 'ta', ctor: r.pick(['Uint8Array', 'Uint16Array', 'Uint32Array', 'Int8Array', 'Int16Array', 'Int32Array', 'Float32Array', 'Uint8ClampedArray', 'Float64Array']) }),
};

// Argument kinds for core / extras / animation subjects.
Object.assign(KINDS, {
  sang: (r: Rng) => val(r.chance(0.15) ? r.pick([0, -0, Math.PI, 2 * Math.PI, -2 * Math.PI, NaN]) : (r.next() - 0.3) * 14),
  div: (r: Rng) => val(r.chance(0.1) ? r.pick([0, 1, 1.5, 0.5, -1]) : r.int(1, 12)),
  seg: (r: Rng) => val(r.chance(0.1) ? r.pick([0, 1, 1.5]) : r.int(1, 8)),
  layer: (r: Rng) => val(r.chance(0.2) ? r.pick([-1, 31, 32, 33, 1.5, NaN, 0]) : r.int(0, 31)),
  etype: (r: Rng) => val(r.pick(EVENT_TYPES)),
  listener: (r: Rng): Spec => ({ k: 'listener', id: r.int(0, 3) }),
  evt: (r: Rng): Spec => ({ k: 'plain', d: { type: r.pick(EVENT_TYPES) } }),
  doc: (r: Rng): Spec => ({ k: 'doc', hidden: r.pick([true, false, undefined]) }),
  dom: (): Spec => ({ k: 'plain', d: {} }),
  tex: (r: Rng): Spec => ({ k: 'tex', w: r.chance(0.15) ? null : r.pick([0, 1, 2, 16, 640]), h: r.pick([0, 1, 2, 9, 480]), rep: [num(r), num(r)], off: [num(r), num(r)] }),
  aspect: (r: Rng) => val(r.chance(0.1) ? r.pick([0, 1, NaN, Infinity]) : 0.2 + r.next() * 4),
  pfmt: (r: Rng) => val(r.chance(0.1) ? r.pick([0, -1, 9999]) : r.pick(FORMATS)),
  ptype: (r: Rng) => val(r.chance(0.1) ? r.pick([0, -1, 9999]) : r.pick(TYPES)),
  half: (r: Rng) => val(r.chance(0.15) ? r.pick([0x7c00, 0xfc00, 0x7e00, 0x8000, 0x3c00, 0x0400, 0x03ff, 65535, -1, 1.5, 70000]) : r.int(0, 65535)),
  halfin: (r: Rng) => val(r.chance(0.15) ? r.pick([65504, -65504, 65505, 1e9, -1e9, NaN, Infinity, -Infinity, 0, -0, 1e-8, 6e-8, 6.1e-5]) : (r.next() - 0.5) * 2 ** r.int(-24, 17)),
  poly: (r: Rng): Spec => ({ k: 'arr', d: flatPoly(r) }),
  holeidx: (r: Rng): Spec => ({ k: 'arr', d: r.chance(0.4) ? [] : [...new Set(Array.from({ length: r.int(1, 2) }, () => r.int(1, 4)))].sort((a, b) => a - b) }),
  dim: (r: Rng) => val(r.pick([2, 2, 2, 3])),
  poly2: (r: Rng): Spec => ({ k: 'list', cls: 'Vector2', ds: Array.from({ length: r.int(3, 8) }, () => [r.int(-4, 4), r.int(-4, 4)]) }),
  holes2: (r: Rng): Spec => ({ k: 'llist', cls: 'Vector2', dss: Array.from({ length: r.int(0, 2) }, () => Array.from({ length: r.int(3, 5) }, () => [r.int(-2, 2) * 0.5, r.int(-2, 2) * 0.5])) }),
  imode: (r: Rng) => val(r.pick([2300, 2301, 2302, 2303, 2304, undefined, 0])),
  tarr: (r: Rng) => val(r.pick([Array, Float32Array, Uint8Array, Float64Array, Int16Array])),
  // sortedArray never terminates unless the value count is a multiple of the stride (in three too), so both are drawn from divisors of 12.
  arr12: (r: Rng): Spec => ({ k: 'arr', d: Array.from({ length: 12 }, () => num(r)) }),
  stride: (r: Rng) => val(r.pick([1, 2, 3, 4, 6])),
  ords: (r: Rng): Spec => ({ k: 'arr', d: Array.from({ length: r.int(0, 6) }, () => r.int(0, 5)) }),
  intarr: (r: Rng): Spec => ({ k: 'arr', d: Array.from({ length: r.int(0, 6) }, () => r.int(-2, 4)) }),
  vname: (r: Rng) => val(r.pick(['value', 'value', 'other'])),
  jkeys: (r: Rng): Spec => ({
    k: 'jkeys',
    keys: Array.from({ length: r.int(0, 4) }, (_, i) => {
      const t = i + (r.chance(0.5) ? 0.5 : 0);
      const c = r.next();
      if (c < 0.2) return { time: t };
      const kind = r.pick(['num', 'arr', 'vec']);
      return { time: t, value: kind === 'num' ? finite(r) : kind === 'arr' ? [finite(r), finite(r)] : { vec: [finite(r), finite(r), finite(r)] } };
    }),
  }),
  tset: (r: Rng): Spec => ({ k: 'json', v: r.pick([undefined, null, {}, { inTangents: [1, 2] }, { inTangents: [1, 2], outTangents: [3, 4] }]) }),
  morphs: morphs(false), morphsn: morphs(true),
  clips: (r: Rng): Spec => ({ k: 'mlist', cls: 'AnimationClip', ds: Array.from({ length: r.int(0, 3) }, () => EXTRA.AnimationClip!(r)) }),
  clipholder: (r: Rng): Spec => ({ k: 'mlist', cls: 'AnimationClip', ds: Array.from({ length: r.int(0, 2) }, () => EXTRA.AnimationClip!(r)), holder: r.pick(['obj', 'geo'] as const) }),
  clipname: (r: Rng) => val(r.pick(['clip0', 'clip1', 'clip2', 'nope'])),
  // objects
  ed: maker('EventDispatcher'), ly: maker('Layers'), clk: maker('Clock'), tmr: maker('Timer'), ctl: maker('Controls'), crv: maker('Curve'),
  lc: maker('LineCurve'), lc3: maker('LineCurve3'), qb: maker('QuadraticBezierCurve'), qb3: maker('QuadraticBezierCurve3'),
  cb: maker('CubicBezierCurve'), cb3: maker('CubicBezierCurve3'), ell: maker('EllipseCurve'), arc: maker('ArcCurve'),
  spl: maker('SplineCurve'), cr3: maker('CatmullRomCurve3'), cpath: maker('CurvePath'), path: maker('Path'), shape: maker('Shape'), spath: maker('ShapePath'),
  ktrk: maker('KeyframeTrack'), ntrk: maker('NumberKeyframeTrack'), vtrk: maker('VectorKeyframeTrack'), ctrk: maker('ColorKeyframeTrack'),
  qtrk: maker('QuaternionKeyframeTrack'), btrk: maker('BooleanKeyframeTrack'), strk: maker('StringKeyframeTrack'), clip: maker('AnimationClip'),
  trk: (r: Rng): Spec => maker(r.pick(TRACK_CLASSES))(r),
  c2: (r: Rng): Spec => maker(r.pick(SPLINE_CURVES))(r),
  // JSON from real three (`toJSON`), one kind per class
  crvj: jsonOf('Curve'), lcj: jsonOf('LineCurve'), lc3j: jsonOf('LineCurve3'), qbj: jsonOf('QuadraticBezierCurve'), qb3j: jsonOf('QuadraticBezierCurve3'),
  cbj: jsonOf('CubicBezierCurve'), cb3j: jsonOf('CubicBezierCurve3'), ellj: jsonOf('EllipseCurve'), arcj: jsonOf('ArcCurve'), splj: jsonOf('SplineCurve'),
  cr3j: jsonOf('CatmullRomCurve3'), cpathj: jsonOf('CurvePath'), pathj: jsonOf('Path'), shapej: jsonOf('Shape'),
  clipj: (r: Rng): Spec => {
    const v = (MAKE.AnimationClip!(REAL, EXTRA.AnimationClip!(r)) as { toJSON(): Record<string, unknown> }).toJSON();
    if (r.chance(0.3)) v.fps = r.pick([1, 24, 30]);
    return { k: 'json', v };
  },
  // `keys`-form track JSON (no times/values), as AnimationClip.parse accepts
  clipkeys: (r: Rng): Spec => ({ k: 'json', v: {
    name: 'k', duration: -1, uuid: 'u', blendMode: 2500, tracks: [{ name: '.a', type: r.pick(['number', 'vector', 'quaternion', 'bool', 'string', 'bogus']), keys: [{ time: 0, value: 1 }, { time: 1, value: 2 }, { time: 2 }] }],
  } }),
  trkj: jsonOf('NumberKeyframeTrack'),
});


// ---------------------------------------------------------------- textures, render targets, uniforms, fog, images

const MAPPINGS = [300, 301, 302, 303, 304];
const WRAPS = [1000, 1001, 1002];
const MAGS = [1003, 1006];
const MINS = [1003, 1004, 1005, 1006, 1007, 1008];
const COLOR_SPACES = ['', 'srgb', 'srgb-linear', 'display-p3'];
const DEPTH_FORMATS = [1026, 1027];
/** A pick from `list`, or -1 (= pass `undefined`, so the constructor default applies). */
const opt = (r: Rng, list: readonly number[]): number => (r.chance(0.3) ? -1 : r.pick(list));
/** mapping, wrapS, wrapT, magFilter, minFilter, format, type, anisotropy. */
const sampler = (r: Rng): number[] => [opt(r, MAPPINGS), opt(r, WRAPS), opt(r, WRAPS), opt(r, MAGS), opt(r, MINS), opt(r, FORMATS), opt(r, TYPES), opt(r, [1, 2, 4, 16, 0.5])];
const csOpt = (r: Rng): number => (r.chance(0.3) ? -1 : r.int(0, 3));
const small6 = (r: Rng): number => r.int(0, 6);
const domIdx = (kinds: readonly DomKind[]) => (r: Rng): number[] => [r.chance(0.15) ? -1 : DOM_KINDS.indexOf(r.pick(kinds)), small6(r), small6(r)];
const optDim = (r: Rng): number => (r.chance(0.2) ? -1 : small6(r));
const U = (d: number[], i: number): number | undefined => (d[i]! < 0 ? undefined : d[i]);
const domAt = (d: number[], i: number): unknown => (d[i]! < 0 ? undefined : makeDom(DOM_KINDS[d[i]!]!, d[i + 1]!, d[i + 2]!));
/** Unpacks the 8 sampler values at `i`. */
const smp = (d: number[], i: number) => ({ mapping: U(d, i), wrapS: U(d, i + 1), wrapT: U(d, i + 2), mag: U(d, i + 3), min: U(d, i + 4), format: U(d, i + 5), type: U(d, i + 6), aniso: U(d, i + 7) });
const cs = (d: number[], i: number): string | undefined => (d[i]! < 0 ? undefined : COLOR_SPACES[d[i]!]);
const TYPED = [Uint8Array, Float32Array, Uint16Array] as const;
/** [kind, length]: kind -1 = undefined, 0 = null, 1.. = a typed array of that class. */
const typedData = (r: Rng): number[] => [r.chance(0.2) ? -1 : r.chance(0.2) ? 0 : r.int(1, 3), r.int(0, 8)];
const typedAt = (d: number[], i: number): unknown => (d[i]! < 0 ? undefined : d[i] === 0 ? null : new TYPED[d[i]! - 1]!(Array.from({ length: d[i + 1]! }, (_, k) => (k % 5 === 4 ? NaN : (k * 3) % 7))));

const VIDEO_KINDS: DomKind[] = ['video', 'videoLegacy', 'videoReady', 'plain', 'frame'];
const mips = (n: number | undefined, w: number, h: number) => (n === undefined ? undefined : Array.from({ length: n }, (_, i) => ({ data: new Uint8Array(4 + i), width: w >> i, height: h >> i })));

const TEXTURE_EXTRA: Record<string, (r: Rng) => number[]> = {
  Texture: (r) => [...domIdx(DOM_KINDS)(r), ...sampler(r), csOpt(r)],
  CanvasTexture: (r) => [...domIdx(['canvas', 'canvas', 'image', 'plain'])(r), ...sampler(r)],
  DataTexture: (r) => [...typedData(r), optDim(r), optDim(r), ...sampler(r), csOpt(r)],
  Data3DTexture: (r) => [...typedData(r), optDim(r), optDim(r), optDim(r)],
  DataArrayTexture: (r) => [...typedData(r), optDim(r), optDim(r), optDim(r)],
  VideoTexture: (r) => [...domIdx(VIDEO_KINDS)(r).map((x, i) => (i === 0 && x < 0 ? DOM_KINDS.indexOf('video') : x)), ...sampler(r)],
  VideoFrameTexture: (r) => sampler(r),
  CubeTexture: (r) => [r.int(-1, 2), small6(r), small6(r), ...sampler(r), csOpt(r)],
  DepthTexture: (r) => [optDim(r), optDim(r), opt(r, TYPES), ...sampler(r).slice(0, 5), opt(r, [1, 2, 4]), opt(r, DEPTH_FORMATS), opt(r, [1, 3])],
  CubeDepthTexture: (r) => [small6(r), opt(r, TYPES), ...sampler(r).slice(0, 5), opt(r, [1, 2]), opt(r, DEPTH_FORMATS)],
  CompressedTexture: (r) => [r.int(-1, 3), small6(r), small6(r), ...sampler(r), csOpt(r)],
  CompressedArrayTexture: (r) => [r.int(0, 3), small6(r), small6(r), small6(r), opt(r, FORMATS), opt(r, TYPES)],
  CompressedCubeTexture: (r) => [small6(r), small6(r), opt(r, FORMATS), opt(r, TYPES)],
  FramebufferTexture: (r) => [small6(r), small6(r)],
  ExternalTexture: (r) => [r.int(0, 2)],
  HTMLTexture: (r) => [r.int(0, 4), ...sampler(r)],
};
Object.assign(EXTRA, TEXTURE_EXTRA);
Object.assign(EXTRA_DATA, TEXTURE_EXTRA);
Object.assign(MAKE, {
  Texture: (l: Lib, d: number[]) => { const p = smp(d, 3); return new l.Texture(domAt(d, 0), p.mapping, p.wrapS, p.wrapT, p.mag, p.min, p.format, p.type, p.aniso, cs(d, 11)); },
  CanvasTexture: (l: Lib, d: number[]) => { const p = smp(d, 3); return new l.CanvasTexture(domAt(d, 0), p.mapping, p.wrapS, p.wrapT, p.mag, p.min, p.format, p.type, p.aniso); },
  DataTexture: (l: Lib, d: number[]) => { const p = smp(d, 4); return new l.DataTexture(typedAt(d, 0), U(d, 2), U(d, 3), p.format, p.type, p.mapping, p.wrapS, p.wrapT, p.mag, p.min, p.aniso, cs(d, 12)); },
  Data3DTexture: (l: Lib, d: number[]) => new l.Data3DTexture(typedAt(d, 0), U(d, 2), U(d, 3), U(d, 4)),
  DataArrayTexture: (l: Lib, d: number[]) => new l.DataArrayTexture(typedAt(d, 0), U(d, 2), U(d, 3), U(d, 4)),
  VideoTexture: (l: Lib, d: number[]) => { const p = smp(d, 3); return new l.VideoTexture(domAt(d, 0), p.mapping, p.wrapS, p.wrapT, p.mag, p.min, p.format, p.type, p.aniso); },
  VideoFrameTexture: (l: Lib, d: number[]) => { const p = smp(d, 0); return new l.VideoFrameTexture(p.mapping, p.wrapS, p.wrapT, p.mag, p.min, p.format, p.type, p.aniso); },
  CubeTexture: (l: Lib, d: number[]) => {
    const images = d[0] === -1 ? undefined : d[0] === 0 ? [] : makeDom(d[0] === 1 ? 'cubeImages' : 'cubeData', d[1]!, d[2]!);
    const p = smp(d, 3);
    return new l.CubeTexture(images, p.mapping, p.wrapS, p.wrapT, p.mag, p.min, p.format, p.type, p.aniso, cs(d, 11));
  },
  DepthTexture: (l: Lib, d: number[]) => new l.DepthTexture(U(d, 0), U(d, 1), U(d, 2), U(d, 3), U(d, 4), U(d, 5), U(d, 6), U(d, 7), U(d, 8), U(d, 9), U(d, 10)),
  CubeDepthTexture: (l: Lib, d: number[]) => new l.CubeDepthTexture(d[0], U(d, 1), U(d, 2), U(d, 3), U(d, 4), U(d, 5), U(d, 6), U(d, 7), U(d, 8)),
  CompressedTexture: (l: Lib, d: number[]) => { const p = smp(d, 3); return new l.CompressedTexture(mips(U(d, 0), d[1]!, d[2]!), d[1], d[2], p.format, p.type, p.mapping, p.wrapS, p.wrapT, p.mag, p.min, p.aniso, cs(d, 11)); },
  CompressedArrayTexture: (l: Lib, d: number[]) => new l.CompressedArrayTexture(mips(d[0]!, d[1]!, d[2]!), d[1], d[2], d[3], U(d, 4), U(d, 5)),
  CompressedCubeTexture: (l: Lib, d: number[]) => new l.CompressedCubeTexture(Array.from({ length: 6 }, (_, i) => ({ width: d[0]! + i, height: d[1] })), U(d, 2), U(d, 3)),
  FramebufferTexture: (l: Lib, d: number[]) => new l.FramebufferTexture(d[0], d[1]),
  ExternalTexture: (l: Lib, d: number[]) => (d[0] === 0 ? new l.ExternalTexture() : new l.ExternalTexture(d[0] === 1 ? null : { gpu: true })),
  HTMLTexture: (l: Lib, d: number[]) => {
    const parents = [null, {}, new FakePaintParent(), { onpaint: null }];
    const p = smp(d, 1);
    return new l.HTMLTexture(d[0] === 0 ? undefined : { parentNode: parents[d[0]! - 1] }, p.mapping, p.wrapS, p.wrapT, p.mag, p.min, p.format, p.type, p.aniso);
  },
});

// TextureSource / Source: [kind (-1 = no argument), w, h].
Object.assign(EXTRA, { TextureSource: domIdx(DOM_KINDS), Source: domIdx(DOM_KINDS) });
Object.assign(EXTRA_DATA, { TextureSource: EXTRA.TextureSource, Source: EXTRA.Source });
Object.assign(MAKE, {
  TextureSource: (l: Lib, d: number[]) => (d[0]! < 0 ? new l.TextureSource() : new l.TextureSource(domAt(d, 0))),
  Source: (l: Lib, d: number[]) => (d[0]! < 0 ? new l.Source() : new l.Source(domAt(d, 0))),
});

// Render targets: [w, h, depth, mask, count, magFilter, wrapR, samples] (-1 = undefined); `mask` picks which options are present.
const RT_CLASSES = ['RenderTarget', 'WebGLRenderTarget', 'RenderTarget3D', 'WebGL3DRenderTarget', 'WebGLArrayRenderTarget'];
const rtData = (r: Rng): number[] => [optDim(r), optDim(r), r.int(-1, 4), r.chance(0.2) ? -1 : r.int(0, 0xffff), r.int(1, 3), r.pick(MAGS), r.pick(WRAPS), r.pick([0, 2, 4])];
const rtOptions = (l: Lib, d: number[]): Record<string, unknown> | undefined => {
  const mask = d[3]!;
  if (mask < 0) return undefined;
  const o: Record<string, unknown> = {};
  const table: [number, string, () => unknown][] = [
    [1, 'count', () => d[4]], [2, 'depth', () => 2], [4, 'magFilter', () => d[5]], [8, 'wrapR', () => d[6]], [16, 'minFilter', () => d[5] === 1003 ? 1004 : 1008],
    [32, 'depthBuffer', () => false], [64, 'stencilBuffer', () => true], [128, 'samples', () => d[7]], [256, 'multiview', () => true],
    [512, 'depthTexture', () => new l.DepthTexture(d[0]! < 0 ? 4 : d[0], 4)], [1024, 'flipY', () => true], [2048, 'colorSpace', () => 'srgb'],
    [4096, 'format', () => 1023], [8192, 'mapping', () => 301], [16384, 'generateMipmaps', () => true], [32768, 'anisotropy', () => d[7]],
  ];
  for (const [bit, key, value] of table) if (mask & bit) o[key] = value();
  if (mask & 2048 && mask & 1) o.wrapS = undefined; // an explicitly undefined option, as callers forwarding optional values pass
  return o;
};
const rtMake = (cls: string) => (l: Lib, d: number[]) => {
  const C = l[cls as keyof Lib] as Ctor;
  return cls.includes('3D') || cls === 'WebGLArrayRenderTarget' ? new C(U(d, 0), U(d, 1), U(d, 2), rtOptions(l, d)) : new C(U(d, 0), U(d, 1), rtOptions(l, d));
};
for (const cls of RT_CLASSES) { EXTRA[cls] = rtData; EXTRA_DATA[cls] = rtData; MAKE[cls] = rtMake(cls); }

// Fog: [colorKind (0 hex, 1 css string, 2 Color, 3 none), color, near (-1 = default), far].
const fogData = (r: Rng): number[] => [r.int(0, 3), r.int(0, 0xffffff), opt(r, [0.1, 1, 10, -5, 0]), opt(r, [10, 1000, 0, -1])];
const fogColor = (l: Lib, d: number[]): unknown => (d[0] === 0 ? d[1] : d[0] === 1 ? STYLES[d[1]! % STYLES.length] : d[0] === 2 ? new l.Color(d[1]) : undefined);
for (const cls of ['Fog', 'FogExp2']) { EXTRA[cls] = fogData; EXTRA_DATA[cls] = fogData; }
MAKE.Fog = (l: Lib, d: number[]) => new l.Fog(fogColor(l, d), U(d, 2), U(d, 3));
MAKE.FogExp2 = (l: Lib, d: number[]) => new l.FogExp2(fogColor(l, d), U(d, 2));

const TEXTURE_CLASSES = Object.keys(TEXTURE_EXTRA);
const uvalOf = (r: Rng): UVal => {
  const c = r.int(0, 11);
  const nums = (n: number) => Array.from({ length: n }, () => (r.chance(0.1) ? num(r) : r.int(-3, 3) + r.next()));
  const COUNTS = { v2: 2, v3: 3, v4: 4, q: 4, col: 3, m3: 9, m4: 16 } as const;
  if (c === 0) return { t: 'prim', v: num(r) };
  if (c === 1) return { t: 'prim', v: r.chance(0.5) };
  if (c === 2) return { t: 'prim', v: r.pick(['a', '']) };
  if (c === 3) return { t: 'prim', v: null };
  if (c <= 7) { const cls = r.pick(['v2', 'v3', 'v4', 'q', 'col', 'm3', 'm4'] as const); return { t: 'obj', cls, d: nums(COUNTS[cls]) }; }
  if (c === 8) return { t: 'tex', rt: r.chance(0.3), mapping: r.pick([300, 301]) };
  if (c === 9) return { t: 'arr', d: nums(r.int(0, 4)) };
  const cls = r.pick(['v2', 'v3', 'col'] as const);
  return { t: 'objs', cls, ds: Array.from({ length: r.int(0, 3) }, () => nums(COUNTS[cls])) };
};
const unifsOf = (r: Rng): Record<string, Record<string, UVal>> => Object.fromEntries(Array.from({ length: r.int(0, 4) }, (_, i) => [`u${r.int(0, 5)}_${i % 3}`, Object.fromEntries([['value', uvalOf(r)], ...(r.chance(0.3) ? [['extra', uvalOf(r)] as [string, UVal]] : [])])]));
const ugroupOf = (r: Rng): Extract<Spec, { k: 'ugroup' }> => ({ k: 'ugroup', name: r.pick(['', 'g', 'camera']), usage: r.pick([35044, 35048, 35040]), entries: Array.from({ length: r.int(0, 3) }, () => (r.chance(0.3) ? Array.from({ length: r.int(0, 2) }, () => uvalOf(r)) : uvalOf(r))) });
const domOfKinds = (kinds: readonly DomKind[]) => (r: Rng): Spec => ({ k: 'dom', kind: r.pick(kinds), w: small6(r), h: small6(r) });
const IMAGEISH: DomKind[] = ['image', 'imageData64', 'canvas', 'bitmap', 'imagedata', 'plain', 'empty', 'data8'];
const tvalsOf = (r: Rng): Spec => {
  const pickVal = (key: string): unknown => {
    switch (key) {
      case 'name': return r.pick(['', 'tex']);
      case 'mapping': return r.pick(MAPPINGS);
      case 'wrapS': case 'wrapT': case 'wrapR': return r.pick(WRAPS);
      case 'magFilter': return r.pick(MAGS);
      case 'minFilter': return r.pick(MINS);
      case 'anisotropy': return r.pick([1, 4, 16]);
      case 'format': return r.pick(FORMATS);
      case 'type': return r.pick(TYPES);
      case 'colorSpace': return r.pick(COLOR_SPACES);
      case 'flipY': case 'generateMipmaps': case 'premultiplyAlpha': case 'mipmapsAutoUpdate': case 'normalized': case 'matrixAutoUpdate': return r.chance(0.5);
      case 'unpackAlignment': case 'channel': return r.pick([1, 2, 4, 8]);
      case 'rotation': return num(r);
      case 'internalFormat': return r.pick([null, 'RGBA8']);
      case 'offset': case 'repeat': case 'center': return r.chance(0.8) ? { v2: [num(r), num(r)] } : { v3: [1, 2, 3] };
      case 'matrix': return { m3: Array.from({ length: 9 }, () => num(r)) };
      case 'userData': return { a: r.int(0, 3) };
      case 'image': return { dom: [r.pick(DOM_KINDS), small6(r), small6(r)] };
      default: return r.chance(0.5) ? 1 : { undef: true };
    }
  };
  const keys = ['name', 'mapping', 'wrapS', 'wrapT', 'wrapR', 'magFilter', 'minFilter', 'anisotropy', 'format', 'type', 'colorSpace', 'flipY', 'generateMipmaps', 'premultiplyAlpha', 'unpackAlignment', 'channel', 'rotation', 'internalFormat', 'offset', 'repeat', 'center', 'matrix', 'userData', 'mipmapsAutoUpdate', 'normalized', 'matrixAutoUpdate', 'image', 'width', 'needsUpdate', 'nonexistent'];
  const e = Array.from({ length: r.int(0, 5) }, () => { const k = r.pick(keys); return [k, r.chance(0.08) ? { undef: true } : pickVal(k)] as [string, unknown]; });
  return { k: 'tvals', e };
};

Object.assign(KINDS, {
  tsrc: maker('TextureSource'), tsrcd: maker('Source'),
  txany: (r: Rng): Spec => maker(r.pick(TEXTURE_CLASSES))(r),
  dimg: domOfKinds(DOM_KINDS), dimgi: domOfKinds(IMAGEISH),
  dtype: (r: Rng) => val(r.pick([...EVENT_TYPES, 'dispose'])),
  devt: (r: Rng): Spec => ({ k: 'plain', d: { type: r.pick([...EVENT_TYPES, 'dispose']) } }),
  meta: (r: Rng): Spec => r.pick<Spec>([val(undefined), val('root'), { k: 'slot', slot: 'metaA', make: { k: 'meta' } }, { k: 'slot', slot: 'metaA', make: { k: 'meta' } }, { k: 'slot', slot: 'metaB', make: { k: 'meta' } }]),
  tvals: tvalsOf,
  cubeimgs: (r: Rng): Spec => ({ k: 'dom', kind: r.pick(['cubeImages', 'cubeData', 'null'] as const), w: small6(r), h: small6(r) }),
  vframe: (r: Rng): Spec => ({ k: 'dom', kind: r.pick(['frame', 'plain', 'null'] as const), w: small6(r), h: small6(r) }),
  cmpfn: (r: Rng) => val(r.pick([null, 512, 513, 514, 515, 516, 517, 518, 519])),
  gpu: (r: Rng) => val(r.pick([null, undefined, { gpu: 1 }])),
  rtsize: (r: Rng) => val(r.chance(0.2) ? r.pick([0, -1, 1.5, NaN]) : r.int(1, 64)),
  // persisted per run, so a depth texture detached by one step is seen again (with its `renderTarget` link) when a later step reuses it
  depthtex: (r: Rng): Spec => (r.chance(0.25) ? val(null) : { k: 'slot', slot: `depth${r.int(0, 1)}`, make: maker('DepthTexture')(r) }),
  rtopts: (r: Rng): Spec => ({ k: 'plain', d: Object.fromEntries(r.chance(0.5) ? [['magFilter', r.pick(MAGS)], ['wrapR', r.pick(WRAPS)]] : [['flipY', 1], ['internalFormat', 'RGBA8'], ['colorSpace', r.pick(COLOR_SPACES)]]) }),
  usage: (r: Rng) => val(r.pick([35040, 35041, 35042, 35044, 35045, 35046, 35048, 35049])),
  uval: (r: Rng): Spec => ({ k: 'uval', v: uvalOf(r) }),
  uni: (r: Rng): Spec => ({ k: 'uniform', v: uvalOf(r) }),
  unip: (r: Rng): Spec => ({ k: 'slot', slot: `uni${r.int(0, 2)}`, make: { k: 'uniform', v: uvalOf(r) } }),
  unipa: (r: Rng): Spec => ({ k: 'slot', slot: `unia${r.int(0, 1)}`, make: { k: 'uval', v: { t: 'arr', d: [] } } }),
  ugrp: ugroupOf,
  unifs: (r: Rng): Spec => ({ k: 'unifs', u: unifsOf(r) }),
  unifslist: (r: Rng): Spec => ({ k: 'unifslist', us: Array.from({ length: r.int(0, 3) }, () => unifsOf(r)) }),
  ugroups: (r: Rng): Spec => ({ k: 'ugroups', gs: Array.from({ length: r.int(0, 3) }, () => ugroupOf(r)) }),
  rend: (r: Rng): Spec => ({ k: 'rend', rt: r.pick(['none', 'plain', 'xr', 'xrfalse'] as const), outputCs: r.pick(COLOR_SPACES), rtCs: r.pick(COLOR_SPACES) }),
  fogc: (r: Rng): Spec => val(r.pick([0xff0000, 'red', 0, '#fff', undefined])),
  fogn: (r: Rng) => val(r.pick([0, 1, 10, -5, NaN, 1000])),
  sstr: (r: Rng) => val(r.pick(['', 'fog', 'x'])),
  // objects
  ...Object.fromEntries([...TEXTURE_CLASSES, ...RT_CLASSES, 'Fog', 'FogExp2'].map((c) => [`tx.${c}`, maker(c)])),
});

const SHORT: Record<string, string> = { v2: 'Vector2', v3: 'Vector3', v4: 'Vector4', q: 'Quaternion', e: 'Euler', m2: 'Matrix2', m3: 'Matrix3', m4: 'Matrix4', c: 'Color' };


/** Real three object tree for `o3` specs (random uuids are skipped by `snap`, so two separately built trees are comparable). */
function buildTree(n: Node3): THREE.Object3D {
  const geometry = n.geo === 'box' ? new THREE.BoxGeometry(...(n.size as [number, number, number])) : n.geo === 'sphere' ? new THREE.SphereGeometry(n.size[0], 8, 6) : new THREE.BufferGeometry();
  let o: THREE.Object3D;
  switch (n.type) {
    case 'group': o = new THREE.Group(); break;
    case 'mesh': o = new THREE.Mesh(geometry); break;
    case 'points': o = new THREE.Points(geometry); break;
    case 'line': o = new THREE.Line(geometry); break;
    case 'sprite': o = new THREE.Sprite(); break;
    case 'instanced': {
      const im = new THREE.InstancedMesh(geometry, undefined, 3);
      for (let i = 0; i < 3; i++) im.setMatrixAt(i, new THREE.Matrix4().makeTranslation(i * 2, i, -i));
      o = im;
      break;
    }
    case 'batched': {
      const bm = new THREE.BatchedMesh(2, 1024, 2048);
      if (n.geo !== 'none') { const g = bm.addGeometry(geometry); bm.addInstance(g); }
      o = bm;
      break;
    }
  }
  const g = (o as { geometry?: THREE.BufferGeometry }).geometry;
  if (n.precompute && g && !(o as { isSprite?: boolean }).isSprite) { g.computeBoundingBox(); g.computeBoundingSphere(); }
  o.position.set(n.pos[0]!, n.pos[1]!, n.pos[2]!);
  o.rotation.set(n.rot[0]!, n.rot[1]!, n.rot[2]!);
  o.scale.set(n.scale[0]!, n.scale[1]!, n.scale[2]!);
  for (const kid of n.kids) o.add(buildTree(kid));
  if (n.updateWorld) o.updateMatrixWorld(true);
  return o;
}

function buildCameras(cams: CamData[]): THREE.ArrayCamera {
  const list = cams.map((c) => {
    const cam = new THREE.PerspectiveCamera(c.fov, c.aspect, c.near, c.far);
    cam.position.set(c.pos[0]!, c.pos[1]!, c.pos[2]!);
    cam.rotation.set(c.rot[0]!, c.rot[1]!, c.rot[2]!);
    if (c.gpu) cam.coordinateSystem = THREE.WebGPUCoordinateSystem;
    (cam as unknown as { _reversedDepth: boolean })._reversedDepth = c.rev;
    cam.updateProjectionMatrix();
    cam.updateMatrixWorld(true);
    return cam;
  });
  const array = new THREE.ArrayCamera(list);
  return array;
}

/** Build the lib-specific value for a spec. `counter` receives onChange calls for Euler/Quaternion. */
export function build(lib: Lib, s: Spec, counter?: { n: number }, slots?: Map<string, unknown>): unknown {
  switch (s.k) {
    case 'val': return s.v;
    case 'obj': {
      const C = lib[SHORT[s.cls] as keyof Lib] as Ctor;
      const o = new C();
      if (s.cls === 'm2' || s.cls === 'm3' || s.cls === 'm4') (o.elements as number[]).splice(0, s.d.length, ...s.d);
      else if (s.cls === 'e') (o.set as (...a: unknown[]) => unknown)(...s.d, s.order);
      else if (s.cls === 'c') (o.set as (...a: unknown[]) => unknown)(s.d[0], s.d[1], s.d[2]);
      else (o.set as (...a: unknown[]) => unknown)(...s.d);
      if (counter && typeof o._onChange === 'function') (o._onChange as (cb: () => void) => void)(() => { counter.n++; });
      return o;
    }
    case 'arr': return s.f32 ? Float32Array.from(s.d as number[]) : [...s.d];
    case 'attr': return new THREE.BufferAttribute(Float32Array.from(s.d), s.size);
    case 'plain': return { ...s.d };
    case 'cam': {
      const [a, b, c, d] = s.d.map((e) => { const m = new (lib.Matrix4)(); (m.elements as number[]).splice(0, 16, ...e); return m; });
      return { matrixWorld: a, matrixWorldInverse: b, projectionMatrix: c, projectionMatrixInverse: d };
    }
    case 'ta': return new (globalThis as unknown as Record<string, new (n: number) => unknown>)[s.ctor]!(4);
    case 'make': return MAKE[s.cls]!(lib, s.d);
    case 'list': return s.ds.map((d) => new (lib[s.cls as keyof Lib] as Ctor)(...d));
    case 'o3': return buildTree(s.tree);
    case 'acam': {
      const cam = buildCameras(s.cams);
      if (!s.into) return cam;
      const fa = new lib.FrustumArray();
      (fa.setFromArrayCamera as (c: unknown) => unknown)(cam);
      return fa;
    }
    case 'json': return structuredClone(s.v);
    case 'listener': return listenerFor(lib, s.id);
    case 'doc': {
      const listeners: unknown[] = [];
      return { ...(s.hidden === undefined ? {} : { hidden: s.hidden }), listeners, addEventListener(_t: string, fn: unknown) { listeners.push(fn); }, removeEventListener(_t: string, fn: unknown) { const i = listeners.indexOf(fn); if (i >= 0) listeners.splice(i, 1); } };
    }
    case 'tex': return { image: s.w === null ? null : { width: s.w, height: s.h }, repeat: { x: s.rep[0], y: s.rep[1] }, offset: { x: s.off[0], y: s.off[1] } };
    case 'mlist': {
      const list = s.ds.map((d) => MAKE[s.cls]!(lib, d));
      return s.holder === 'obj' ? { animations: list } : s.holder === 'geo' ? { geometry: { animations: list }, animations: [] } : list;
    }
    case 'llist': return s.dss.map((ds) => ds.map((d) => new (lib[s.cls as keyof Lib] as Ctor)(...d)));
    case 'jkeys': return s.keys.map((k) => ({ time: k.time, ...('value' in k ? { value: typeof k.value === 'object' && !Array.isArray(k.value) ? new lib.Vector3(...(k.value as { vec: number[] }).vec) : Array.isArray(k.value) ? [...k.value] : k.value } : {}) }));
    case 'interp': {
      const A = s.f64 ? Float64Array : Float32Array;
      return new (lib[s.cls as keyof Lib] as Ctor)(A.from(s.pp), A.from(s.vals), s.size);
    }
    case 'dom': return makeDom(s.kind, s.w, s.h);
    case 'tvals': return Object.fromEntries(s.e.map(([k, v]) => [k, buildTval(lib, v, slots)]));
    case 'tval': return buildTval(lib, s.v, slots);
    case 'ctor': return new (lib[s.cls as keyof Lib] as Ctor)(...s.args.map((a) => build(lib, a, counter, slots)));
    case 'slot': { // a value that persists across the steps of one run (so later steps can reuse or remove it)
      if (!slots) return build(lib, s.make, counter);
      if (!slots.has(s.slot)) slots.set(s.slot, build(lib, s.make, counter));
      return slots.get(s.slot);
    }
    case 'meta': return { images: {}, textures: {} };
    case 'uval': return buildUval(lib, s.v);
    case 'uniform': return new lib.Uniform(buildUval(lib, s.v));
    case 'unifs': return buildUniforms(lib, s.u);
    case 'unifslist': return s.us.map((u) => buildUniforms(lib, u));
    case 'ugroup': {
      const g = new lib.UniformsGroup() as Record<string, unknown> & { add(u: unknown): unknown };
      g.name = s.name;
      g.usage = s.usage;
      for (const e of s.entries) g.add(Array.isArray(e) ? e.map((v) => new lib.Uniform(buildUval(lib, v))) : new lib.Uniform(buildUval(lib, e)));
      return g;
    }
    case 'ugroups': return s.gs.map((g) => build(lib, g));
    case 'rend': {
      const texture = { colorSpace: s.rtCs };
      const rt = s.rt === 'none' ? null : { texture, ...(s.rt === 'xr' ? { isXRRenderTarget: true } : s.rt === 'xrfalse' ? { isXRRenderTarget: false } : {}) };
      return { outputColorSpace: s.outputCs, getRenderTarget: () => rt };
    }
  }
}

/** A `tvals` value: plain data, or a marker for what JSON cannot carry (undefined, math objects, DOM fakes). */
function buildTval(lib: Lib, v: unknown, slots?: Map<string, unknown>): unknown {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return v;
  const m = v as Record<string, unknown>;
  if ('undef' in m) return undefined;
  if ('v2' in m) return new lib.Vector2(...(m.v2 as [number, number]));
  if ('v3' in m) return new lib.Vector3(...(m.v3 as [number, number, number]));
  if ('m3' in m) { const o = new lib.Matrix3(); (o.elements as number[]).splice(0, 9, ...(m.m3 as number[])); return o; }
  if ('dom' in m) { const [kind, w, h] = m.dom as [DomKind, number, number]; return makeDom(kind, w, h); }
  if ('spec' in m) return build(lib, m.spec as Spec, undefined, slots); // any spec (Color, Euler, a run-persistent texture, ...)
  if ('plain' in m) return structuredClone(m.plain); // data that must not be shared between the two libraries
  if ('planes' in m) return (m.planes as number[][]).map((d) => new lib.Plane(new lib.Vector3(d[0], d[1], d[2]), d[3]));
  return v;
}

const UOBJ = { v2: 'Vector2', v3: 'Vector3', v4: 'Vector4', q: 'Quaternion', col: 'Color', m3: 'Matrix3', m4: 'Matrix4' } as const;
function buildUval(lib: Lib, v: UVal): unknown {
  switch (v.t) {
    case 'prim': return v.v;
    case 'obj': {
      const o = new (lib[UOBJ[v.cls] as keyof Lib] as Ctor)();
      if (v.cls === 'm3' || v.cls === 'm4') (o.elements as number[]).splice(0, v.d.length, ...v.d);
      else (o.set as (...a: unknown[]) => unknown)(...v.d);
      return o;
    }
    case 'tex': { const t = new lib.Texture(null, v.mapping); t.isRenderTargetTexture = v.rt; return t; }
    case 'arr': return [...v.d];
    case 'objs': return v.ds.map((d) => buildUval(lib, { t: 'obj', cls: v.cls, d }));
  }
}
function buildUniforms(lib: Lib, u: Record<string, Record<string, UVal>>): Record<string, Record<string, unknown>> {
  return Object.fromEntries(Object.entries(u).map(([name, props]) => [name, Object.fromEntries(Object.entries(props).map(([p, v]) => [p, buildUval(lib, v)]))]));
}

// ---------------------------------------------------------------- scene graph (Object3D, Group, Scene)

/**
 * A three-object tree of the lib's own classes: root (Object3D/Group/Scene) -> a (Group) -> b (Object3D), with
 * transforms and flags from `d` and fixed names/uuids so both libraries serialize alike.
 */
const sceneTree = (root: 'Object3D' | 'Group' | 'Scene') => (l: Lib, d: number[]) => {
  const L = l as unknown as Record<string, Ctor>;
  const make = (cls: string, name: string, at: number) => {
    const o = new L[cls]!() as unknown as THREE.Object3D;
    o.name = name;
    o.uuid = `uuid-${name}`;
    o.position.set(d[at]!, d[at + 1]!, d[at + 2]!);
    o.rotation.set(d[at + 3]!, d[at + 4]!, d[at + 5]!);
    o.scale.set(d[at + 6]!, d[at + 7]!, d[at + 8]!);
    return o;
  };
  const r = make(root, 'r', 0);
  const a = make('Group', 'a', 9);
  const b = make('Object3D', 'b', 18);
  b.matrixAutoUpdate = d[27]! > 0;
  a.visible = d[28]! > -4;
  r.add(a);
  a.add(b);
  if (d[29]! > 0) r.updateMatrixWorld(d[29]! > 3);
  return r;
};
const sceneTreeData = (r: Rng): number[] => Array.from({ length: 30 }, (_, i) => (i % 9 >= 6 && i < 27 ? 0.25 + r.next() * 2 : small(r)));
let childCount = 0;
Object.assign(MAKE, {
  Object3DTree: sceneTree('Object3D'), GroupTree: sceneTree('Group'), SceneTree: sceneTree('Scene'),
  Object3DChild: (l: Lib, d: number[]) => {
    const o = new (l as unknown as Record<string, Ctor>).Object3D!() as unknown as THREE.Object3D;
    o.uuid = `child-${d.join()}`;
    o.name = d[3]! > 0 ? 'a' : 'c';
    o.position.set(d[0]!, d[1]!, d[2]!);
    return o;
  },
  /** traverse callback: nudges every visited object and records the visit order in its userData. */
  TraverseFn: (_l: Lib, d: number[]) => (o: THREE.Object3D) => { o.position.x += d[0]!; o.userData.visit = (o.userData.visit ?? 0) + 1; },
});
Object.assign(EXTRA, {
  Object3DTree: sceneTreeData, GroupTree: sceneTreeData, SceneTree: sceneTreeData,
  Object3DChild: (r: Rng) => [small(r), small(r), small(r), r.next() - 0.5, childCount++ % 1000],
  TraverseFn: (r: Rng) => [small(r)],
});
Object.assign(KINDS, {
  o3t: maker('Object3DTree'), o3g: maker('GroupTree'), o3s: maker('SceneTree'), o3c: maker('Object3DChild'), travfn: maker('TraverseFn'),
  nul: () => val(null),
  o3name: (r: Rng) => val(r.pick(['r', 'a', 'b', 'c', 'x'])),
  o3prop: (r: Rng) => val(r.pick(['name', 'type', 'visible', 'matrixAutoUpdate', 'isGroup'])),
  o3val: (r: Rng) => val(r.pick(['a', 'b', 'Group', 'Object3D', 'Scene', true, false])),
});

// ---------------------------------------------------------------- materials

export const MATERIAL_CLASSES = [
  'Material', 'MeshBasicMaterial', 'MeshLambertMaterial', 'MeshPhongMaterial', 'MeshStandardMaterial', 'MeshPhysicalMaterial', 'MeshToonMaterial',
  'MeshNormalMaterial', 'MeshMatcapMaterial', 'MeshDepthMaterial', 'MeshDistanceMaterial', 'LineBasicMaterial', 'LineDashedMaterial',
  'PointsMaterial', 'SpriteMaterial', 'ShadowMaterial', 'ShaderMaterial', 'RawShaderMaterial',
] as const;

/** Generates the marker (see `buildTval`) for one kind of material value. */
type MarkerGen = (r: Rng) => unknown;
const undef = { undef: true };
const weird: MarkerGen = (r) => r.pick<unknown>([null, undef, '', 'x', 0, 1, true, false, NaN, { plain: {} }, { plain: [] }]);
/** With 8% probability a value of the wrong type (what dynamic callers pass), otherwise `ok`. */
const orWeird = (ok: MarkerGen): MarkerGen => (r) => (r.chance(0.08) ? weird(r) : ok(r));
const enumOf = (values: readonly unknown[]): MarkerGen => orWeird((r) => r.pick(values));
const numK: MarkerGen = orWeird((r) => (r.chance(0.5) ? r.int(-3, 6) : num(r, -5, 5)));
const unit: MarkerGen = orWeird((r) => (r.chance(0.2) ? r.pick([0, 1, -0, 0.5]) : r.next()));
const intK: MarkerGen = orWeird((r) => r.pick([0, 1, 0xff, 0x0f, 255, 7, 0xffffffff, -1, 2.5]));
const boolK: MarkerGen = orWeird((r) => r.chance(0.5));
const strK = (...options: string[]): MarkerGen => orWeird((r) => r.pick(options));
const colK: MarkerGen = orWeird((r) => {
  const c = r.next();
  if (c < 0.4) return { spec: objSpec(r, 'c') };
  if (c < 0.7) return r.int(0, 0xffffff);
  return r.pick(STYLES);
});
/** Images three can serialize (so `toJSON` runs through the texture and image caches instead of warning). */
const MAT_IMAGE_KINDS: DomKind[] = ['image', 'canvas', 'imagedata', 'bitmap'];
const MAT_TEXTURE_SLOTS = 3;
/** A texture shared by every step of a run (so `toJSON`'s meta cache sees repeats), `null`, or a non-texture object. */
const texK: MarkerGen = (r) => {
  const c = r.next();
  if (c < 0.25) return null;
  if (c < 0.3) return { spec: val({ isTexture: false }) };
  const d = EXTRA.Texture!(r);
  d[0] = DOM_KINDS.indexOf(r.pick(MAT_IMAGE_KINDS));
  return { spec: { k: 'slot', slot: `mtex${r.int(0, MAT_TEXTURE_SLOTS - 1)}`, make: { k: 'make', cls: 'Texture', d } } };
};
const v2K: MarkerGen = orWeird((r) => (r.chance(0.75) ? { spec: objSpec(r, 'v2') } : r.chance(0.5) ? { spec: objSpec(r, 'v3') } : num(r)));
const eulK: MarkerGen = orWeird((r) => (r.chance(0.8) ? { spec: objSpec(r, 'e') } : r.pick(['x', 1])));
const planesK: MarkerGen = orWeird((r) => (r.chance(0.3) ? null : { planes: Array.from({ length: r.int(0, 3) }, () => [...unit3(r), small(r)]) }));
const udataK: MarkerGen = orWeird((r) => ({ plain: r.pick([{}, { a: 1 }, { a: [1, 2, { b: 'c' }], d: null }, { nested: { x: 1.5 } }]) }));
const defsK: MarkerGen = orWeird((r) => ({ plain: r.pick([{}, { A: '' }, { STANDARD: '', B: 1 }, { PHYSICAL: '' }]) }));
const planeArr2: MarkerGen = orWeird((r) => ({ plain: [num(r, 0, 500), num(r, 0, 800)] }));
const unifsK: MarkerGen = (r) => ({ spec: KINDS.unifs!(r) });
const ugroupsK: MarkerGen = (r) => ({ spec: KINDS.ugroups!(r) });
const shaderSrc = strK('', 'void main() {}', 'precision highp float;');
const FACTORS = [200, 201, 202, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212, 213, 214];
const STENCIL_OPS = [7680, 7681, 7682, 7683, 34055, 34056, 5386];

/** Marker generator of every property any material class carries (also the accessor-backed ones). */
export const MAT_PROPS: Record<string, MarkerGen> = {
  // Material
  uuid: strK('u1', 'u2'), name: strK('', 'a', 'mat'), type: strK('Material', 'X'), version: intK, _alphaTest: numK, alphaTest: numK,
  blending: enumOf([0, 1, 2, 3, 4, 5]), side: enumOf([0, 1, 2]), vertexColors: boolK, opacity: unit, transparent: boolK, alphaHash: boolK,
  blendSrc: enumOf(FACTORS), blendDst: enumOf(FACTORS), blendEquation: enumOf([100, 101, 102, 103, 104]),
  blendSrcAlpha: enumOf([null, ...FACTORS]), blendDstAlpha: enumOf([null, ...FACTORS]), blendEquationAlpha: enumOf([null, 100, 101, 102]),
  blendColor: colK, blendAlpha: unit, depthFunc: enumOf([0, 1, 2, 3, 4, 5, 6, 7]), depthTest: boolK, depthWrite: boolK,
  stencilWriteMask: intK, stencilFunc: enumOf([512, 513, 514, 515, 516, 517, 518, 519]), stencilRef: intK, stencilFuncMask: intK,
  stencilFail: enumOf(STENCIL_OPS), stencilZFail: enumOf(STENCIL_OPS), stencilZPass: enumOf(STENCIL_OPS), stencilWrite: boolK,
  clippingPlanes: planesK, clipIntersection: boolK, clipShadows: boolK, shadowSide: enumOf([null, 0, 1, 2]), colorWrite: boolK,
  precision: enumOf([null, 'highp', 'mediump', 'lowp']), polygonOffset: boolK, polygonOffsetFactor: numK, polygonOffsetUnits: numK,
  dithering: boolK, alphaToCoverage: boolK, premultipliedAlpha: boolK, forceSinglePass: boolK, allowOverride: boolK, visible: boolK,
  toneMapped: boolK, userData: udataK, defines: defsK,
  // shared by the mesh / line / points / sprite materials
  color: colK, map: texK, lightMap: texK, lightMapIntensity: numK, aoMap: texK, aoMapIntensity: numK, specularMap: texK, alphaMap: texK, envMap: texK,
  envMapRotation: eulK, combine: enumOf([0, 1, 2]), reflectivity: unit, refractionRatio: numK, wireframe: boolK, wireframeLinewidth: numK,
  wireframeLinecap: strK('round', 'bevel', 'miter'), wireframeLinejoin: strK('round', 'bevel', 'miter'), fog: boolK,
  emissive: colK, emissiveIntensity: numK, emissiveMap: texK, bumpMap: texK, bumpScale: numK, normalMap: texK, normalMapType: enumOf([0, 1]),
  normalScale: v2K, displacementMap: texK, displacementScale: numK, displacementBias: numK, envMapIntensity: numK, flatShading: boolK,
  specular: colK, shininess: numK, roughness: unit, metalness: unit, roughnessMap: texK, metalnessMap: texK, gradientMap: texK, matcap: texK,
  depthPacking: enumOf([3200, 3201, 3202, 3203]), linewidth: numK, linecap: strK('butt', 'round', 'square'), linejoin: strK('round', 'bevel', 'miter'),
  scale: numK, dashSize: numK, gapSize: numK, size: numK, sizeAttenuation: boolK, rotation: numK,
  // MeshPhysicalMaterial (the accessor-backed ones bump `version` when they cross zero)
  anisotropyRotation: numK, anisotropyMap: texK, clearcoatMap: texK, clearcoatRoughness: unit, clearcoatRoughnessMap: texK, clearcoatNormalScale: v2K,
  clearcoatNormalMap: texK, diffuseRoughnessMap: texK, ior: orWeird((r) => r.pick([1, 1.5, 2, 2.333, 1.0001, 0.5, -1, num(r, 0, 3)])),
  iridescenceMap: texK, iridescenceIOR: numK, iridescenceThicknessMinimum: numK, iridescenceThicknessMaximum: numK, iridescenceThicknessMap: texK,
  sheenColor: colK, sheenColorMap: texK, sheenRoughness: unit, sheenRoughnessMap: texK, transmissionMap: texK, thickness: numK, thicknessMap: texK,
  attenuationDistance: orWeird((r) => r.pick([Infinity, 0, 1, 10, num(r, 0, 20)])), attenuationColor: colK, specularIntensity: unit, specularIntensityMap: texK,
  specularColor: colK, specularColorMap: texK,
  anisotropy: numK, clearcoat: numK, diffuseRoughness: numK, iridescence: numK, dispersion: numK, retroreflectivity: numK, sheen: numK, transmission: numK,
  _anisotropy: numK, _clearcoat: numK, _diffuseRoughness: numK, _dispersion: numK, _iridescence: numK, _retroreflectivity: numK, _sheen: numK, _transmission: numK,
  iridescenceThicknessRange: planeArr2,
  // ShaderMaterial
  uniforms: unifsK, uniformsGroups: ugroupsK, vertexShader: shaderSrc, fragmentShader: shaderSrc, lights: boolK, clipping: boolK,
  extensions: orWeird((r) => ({ plain: { clipCullDistance: r.chance(0.5), multiDraw: r.chance(0.5), other: r.chance(0.5) } })),
  defaultAttributeValues: orWeird((r) => ({ plain: { color: [r.int(0, 1), 1, 1], uv: [0, r.int(0, 1)], uv1: [0, 0] } })),
  index0AttributeName: enumOf([undefined, 'position', 'uv']), uniformsNeedUpdate: boolK, glslVersion: enumOf([null, '100', '300 es']),
};

const MAT_NAMES = new Map<string, string[]>();
/**
 * Own property names of a fresh real instance (enumerable or not) plus accessor names on its prototype chain; `id` is a read-only counter, `is*` flags are exempt.
 * Computed once per class, with an instance of each library so their id counters stay in step.
 */
export function materialPropertyNames(cls: string): string[] {
  let names = MAT_NAMES.get(cls);
  if (names) return names;
  const C = (REAL as unknown as Record<string, Ctor>)[cls]!;
  new (LOCUS as unknown as Record<string, Ctor>)[cls]!();
  const found = new Set(Object.getOwnPropertyNames(new C()).filter((k) => k !== 'id' && !/^is[A-Z]/.test(k)));
  for (let p = C.prototype as object; p !== Object.prototype; p = Object.getPrototypeOf(p)) {
    for (const [k, d] of Object.entries(Object.getOwnPropertyDescriptors(p))) if (d.get && d.set) found.add(k);
  }
  MAT_NAMES.set(cls, names = [...found]);
  return names;
}

const MAT_UNKNOWN_KEYS = ['bogus', 'notAProp', 'onBeforeCompile', 'isMaterial'];
/** A `setValues` parameter bag; `id` (read-only, so assigning it throws) is only offered where a throw is part of the test (not to constructors). */
const matBag = (r: Rng, cls: string, withReadonly = true): Spec => {
  const keys = materialPropertyNames(cls);
  const e: [string, unknown][] = Array.from({ length: r.chance(0.15) ? 0 : r.int(1, 7) }, () => {
    if (r.chance(0.1)) return [r.pick(withReadonly ? [...MAT_UNKNOWN_KEYS, 'id'] : MAT_UNKNOWN_KEYS), r.chance(0.5) ? undef : r.int(0, 3)] as [string, unknown];
    const k = r.pick(keys);
    return [k, r.chance(0.07) ? undef : MAT_PROPS[k]!(r)] as [string, unknown];
  });
  return { k: 'tvals', e };
};
const matCtor = (cls: string) => (r: Rng): Spec => ({ k: 'ctor', cls, args: r.chance(0.25) ? [] : r.chance(0.05) ? [val(undefined)] : [matBag(r, cls, false)] });
const MAT_JSON_EXTRAS: [string, (r: Rng) => unknown][] = [
  ['vertexColors', (r) => r.pick([0, 1, true, false])], ['iridescenceThicknessRange', (r) => [r.int(50, 200), r.int(200, 500)]],
  ['clippingPlanes', (r) => [{ normal: unit3(r), constant: small(r) }]], ['normalScale', (r) => r.pick([2, [1, 2]])],
  ['userData', () => ({ k: [1, 2] })], ['envMapRotation', (r) => [r.next(), r.next(), r.next(), 'XYZ']], ['clearcoatNormalScale', () => [1, 3]],
  ['blendColor', (r) => r.int(0, 0xffffff)], ['color', (r) => r.int(0, 0xffffff)], ['emissive', (r) => r.int(0, 0xffffff)], ['attenuationColor', (r) => r.int(0, 0xffffff)],
  ['sheenColor', (r) => r.int(0, 0xffffff)], ['specularColor', (r) => r.int(0, 0xffffff)], ['specular', (r) => r.int(0, 0xffffff)],
  ['extensions', () => ({ multiDraw: true })], ['defines', () => ({ A: 1 })], ['glslVersion', () => '300 es'], ['lights', () => true], ['clipping', () => true],
];
const TEX_TAGS = ['texA', 'texB', 'texC', 'missing'];
/** JSON from real three's `toJSON` of a material built without textures, then dressed with texture tags, legacy forms and random extras (what `fromJSON` consumes). */
const matJson = (cls: string) => (r: Rng): Spec => {
  const bag = matBag(r, cls, false) as Extract<Spec, { k: 'tvals' }>;
  const plain = { ...bag, e: bag.e.filter(([k]) => MAT_PROPS[k] !== texK) };
  // Built in both libraries, so their id counters stay in step (the harness compares ids); the two JSONs must agree apart from the random uuid.
  const jsonIn = (l: Lib): Record<string, unknown> => {
    const m = build(l, { k: 'ctor', cls, args: [plain] }) as { toJSON(): Record<string, unknown> };
    try { return { ...(JSON.parse(JSON.stringify(m.toJSON())) as Record<string, unknown>), uuid: '' }; } catch { return {}; }
  };
  const json = jsonIn(REAL);
  expect(firstDiff(jsonIn(LOCUS), json), `${cls} toJSON while generating fromJSON input`).toBeUndefined();
  for (const k of materialPropertyNames(cls)) if (MAT_PROPS[k] === texK && r.chance(0.3)) json[k] = r.pick(TEX_TAGS);
  for (const [k, gen] of MAT_JSON_EXTRAS) if (r.chance(0.12)) json[k] = gen(r);
  const uniforms = json.uniforms as Record<string, { type?: string; value: unknown }> | undefined;
  if (uniforms) for (const u of Object.values(uniforms)) if (u.type === 't') u.value = r.pick(TEX_TAGS);
  if (r.chance(0.05)) delete json.uuid;
  else if (r.chance(0.5)) json.uuid = `u-${r.int(0, 9)}`;
  return { k: 'json', v: json };
};

Object.assign(KINDS, {
  ...Object.fromEntries(Object.entries(MAT_PROPS).map(([prop, gen]) => [`mp.${prop}`, (r: Rng): Spec => ({ k: 'tval', v: gen(r) })])),
  ...Object.fromEntries(MATERIAL_CLASSES.flatMap((cls) => [[`mat.${cls}`, matCtor(cls)], [`mparams.${cls}`, (r: Rng) => matBag(r, cls)], [`mjson.${cls}`, matJson(cls)]])),
  matany: (r: Rng): Spec => matCtor(r.pick(MATERIAL_CLASSES))(r),
  mtexs: (): Spec => ({ k: 'tvals', e: TEX_TAGS.slice(0, 3).map((t, i) => [t, { spec: { k: 'slot', slot: `mtex${i}`, make: { k: 'make', cls: 'Texture', d: EXTRA.Texture!(new Rng(i + 1)).map((x, j) => (j === 0 ? DOM_KINDS.indexOf(MAT_IMAGE_KINDS[i]!) : x)) } } }]) }),
  mprim: (r: Rng): Spec => ({ k: 'tval', v: r.pick<unknown>([true, false, 1, 0, 'x', null, undef, 'true']) }),
  // distinct hook functions: `customProgramCacheKey` returns the source text of the installed `onBeforeCompile`
  fnhook: (r: Rng): Spec => val(r.pick([() => 1, function hookA() { return 2; }, undefined, null])),
});

// ---------------------------------------------------------------- buffer attributes and geometries

/** Typed array classes by index in fixture data (both libraries get a fresh array of the same class and values). */
const TA = [Float32Array, Uint8Array, Int8Array, Uint16Array, Int16Array, Uint32Array, Int32Array, Uint8ClampedArray, Float64Array] as const;
const TA_RANGE: readonly [number, number][] = [[-10, 10], [0, 255], [-128, 127], [0, 65535], [-32768, 32767], [0, 2 ** 32 - 1], [-(2 ** 31), 2 ** 31 - 1], [0, 255], [-10, 10]];
/** A value for typed array class `t`: mostly in range (integers for integer arrays), sometimes wild. */
const taValue = (r: Rng, t: number): number => {
  if (r.chance(0.06)) return r.pick([NaN, Infinity, -Infinity, 1e9, -3.5, 0.5, -0]);
  if (t === 0 || t === 8) return r.chance(0.9) ? small(r) : num(r);
  const [lo, hi] = TA_RANGE[t]!;
  return r.chance(0.2) ? r.pick([lo, hi, 0]) : r.int(lo, hi);
};
const taValues = (r: Rng, t: number, n: number): number[] => Array.from({ length: n }, () => taValue(r, t));
/** Item counts: mostly whole items, sometimes a ragged tail (fractional `count`, as three allows). */
const itemValues = (r: Rng, itemSize: number): number => itemSize * r.int(0, 5) + (r.chance(0.1) ? r.int(1, itemSize) : 0);
const typedOf = (d: number[], t: number, from: number): ArrayLike<number> => new TA[t]!(d.slice(from));

const VARIANTS = ['Int8BufferAttribute', 'Uint8BufferAttribute', 'Uint8ClampedBufferAttribute', 'Int16BufferAttribute', 'Uint16BufferAttribute', 'Int32BufferAttribute', 'Uint32BufferAttribute', 'Float16BufferAttribute', 'Float32BufferAttribute'] as const;
const VARIANT_TYPE: Record<string, number> = { Int8BufferAttribute: 2, Uint8BufferAttribute: 1, Uint8ClampedBufferAttribute: 7, Int16BufferAttribute: 4, Uint16BufferAttribute: 3, Int32BufferAttribute: 6, Uint32BufferAttribute: 5, Float16BufferAttribute: 0, Float32BufferAttribute: 0 };
const normOf = (x: number): boolean | undefined => (x === 2 ? undefined : x === 1);

/** Geometry fixture header: [nv, index kind, normal, uv, interleaved, groups, drawStart, drawCount, morph, userData, nIndex]. */
export const GEO_HEADER = 11;
export const geometryData = (r: Rng): number[] => {
  const nv = r.chance(0.1) ? 0 : r.int(1, 6) * 3 - (r.chance(0.1) ? 1 : 0);
  const indexKind = r.pick([0, 0, 1, 2, 3]);
  const normal = r.chance(0.5) ? 1 : 0, uv = r.chance(0.5) ? 1 : 0, interleaved = r.chance(0.2) ? 1 : 0;
  const groups = r.pick([0, 0, 1, 2]);
  const nIndex = indexKind === 0 ? 0 : r.int(0, 4) * 3;
  const morph = r.chance(0.2) ? 1 : 0;
  const vertices = Array.from({ length: nv * 3 }, () => (r.chance(0.95) ? small(r) : num(r)));
  return [
    nv, indexKind, normal, uv, interleaved, groups, r.chance(0.8) ? 0 : r.int(0, 4), r.chance(0.8) ? -1 : r.int(0, 9), morph, r.chance(0.2) ? 1 : 0, nIndex,
    ...vertices,
    ...(normal ? unitsN(r, nv) : []),
    ...(uv ? Array.from({ length: nv * 2 }, () => r.next()) : []),
    ...Array.from({ length: nIndex }, () => r.int(0, Math.max(0, nv - 1))),
    ...Array.from({ length: groups * 3 }, (_, i) => (i % 3 === 2 ? r.int(0, 2) : r.int(0, 9))),
    ...(morph ? Array.from({ length: nv * 3 }, () => small(r)) : []),
  ];
};
export const unitsN = (r: Rng, n: number): number[] => Array.from({ length: n }, () => unit3(r)).flat();
/** Builds the lib's geometry (BufferGeometry or a subclass) from geometryData. */
export const buildGeometry = (cls: string) => (l: Lib, d: number[]) => {
  const L = l as unknown as Record<string, Ctor>;
  const g = new L[cls]!() as unknown as THREE.BufferGeometry;
  g.name = 'geo';
  g.uuid = 'uuid-geo';
  const [nv, indexKind, normal, uv, interleaved, groups, drawStart, drawCount, morph, userData, nIndex] = d as [number, number, number, number, number, number, number, number, number, number, number];
  let at = GEO_HEADER;
  const take = (n: number) => { const out = d.slice(at, at + n); at += n; return out; };
  const positions = take(nv * 3);
  const normals = normal ? take(nv * 3) : [];
  if (interleaved) {
    const stride = normal ? 6 : 3;
    const data = new Float32Array(nv * stride);
    for (let i = 0; i < nv; i++) { data.set(positions.slice(3 * i, 3 * i + 3), i * stride); if (normal) data.set(normals.slice(3 * i, 3 * i + 3), i * stride + 3); }
    const buffer = new L.InterleavedBuffer!(data, stride) as unknown as THREE.InterleavedBuffer;
    buffer.uuid = 'uuid-ib';
    g.setAttribute('position', new L.InterleavedBufferAttribute!(buffer, 3, 0) as unknown as THREE.InterleavedBufferAttribute);
    if (normal) g.setAttribute('normal', new L.InterleavedBufferAttribute!(buffer, 3, 3) as unknown as THREE.InterleavedBufferAttribute);
  } else {
    g.setAttribute('position', new L.BufferAttribute!(new Float32Array(positions), 3) as unknown as THREE.BufferAttribute);
    if (normal) g.setAttribute('normal', new L.Float32BufferAttribute!(normals, 3) as unknown as THREE.BufferAttribute);
  }
  if (uv) g.setAttribute('uv', new L.Float32BufferAttribute!(take(nv * 2), 2) as unknown as THREE.BufferAttribute);
  const index = take(nIndex);
  if (indexKind === 1) g.setIndex(index);
  else if (indexKind === 2) g.setIndex(new L.Uint32BufferAttribute!(index, 1) as unknown as THREE.BufferAttribute);
  else if (indexKind === 3) g.setIndex(new L.BufferAttribute!(new Uint16Array(index), 1) as unknown as THREE.BufferAttribute);
  const groupData = take(groups * 3);
  for (let i = 0; i < groups; i++) g.addGroup(groupData[3 * i]!, groupData[3 * i + 1]!, groupData[3 * i + 2]);
  if (drawStart !== 0 || drawCount !== -1) g.setDrawRange(drawStart, drawCount === -1 ? Infinity : drawCount);
  if (morph) g.morphAttributes.position = [new L.Float32BufferAttribute!(take(nv * 3), 3) as unknown as THREE.BufferAttribute];
  if (userData) g.userData = { tag: 'u' };
  return g;
};

Object.assign(MAKE, {
  BufferAttributeD: (l: Lib, d: number[]) => new l.BufferAttribute(typedOf(d, d[0]!, 3), d[1], d[2] === 1),
  InstancedBufferAttributeD: (l: Lib, d: number[]) => new l.InstancedBufferAttribute(typedOf(d, d[0]!, 4), d[1], d[2] === 1, d[3] === 0 ? undefined : d[3]),
  InterleavedBufferD: (l: Lib, d: number[]) => { const b = new l.InterleavedBuffer(typedOf(d, d[0]!, 2), d[1]); b.uuid = 'uuid-ib'; return b; },
  InstancedInterleavedBufferD: (l: Lib, d: number[]) => { const b = new l.InstancedInterleavedBuffer(typedOf(d, d[0]!, 3), d[1], d[2] === 0 ? undefined : d[2]); b.uuid = 'uuid-iib'; return b; },
  InterleavedBufferAttributeD: (l: Lib, d: number[]) => {
    const b = new l.InterleavedBuffer(typedOf(d, d[0]!, 5), d[1]);
    b.uuid = 'uuid-ib';
    return new l.InterleavedBufferAttribute(b, d[2], d[3], d[4] === 1);
  },
  GLBufferAttributeD: (l: Lib, d: number[]) => new l.GLBufferAttribute({ gl: 'buffer' }, d[0], d[1], d[2], d[3], normOf(d[4]!)),
  BufferGeometryD: buildGeometry('BufferGeometry'),
  InstancedBufferGeometryD: buildGeometry('InstancedBufferGeometry'),
  /** setIndex argument: [kind, ...indices]: 0 plain array, 1 Uint16 attribute, 2 Uint32 attribute, 3 null. */
  IndexArg: (l: Lib, d: number[]) => (d[0] === 3 ? null : d[0] === 0 ? d.slice(1) : d[0] === 1 ? new l.BufferAttribute(new Uint16Array(d.slice(1)), 1) : new l.Uint32BufferAttribute(d.slice(1), 1)),
  /** A typed array of class d[0] (a user-supplied replacement array). */
  TArr: (_l: Lib, d: number[]) => typedOf(d, d[0]!, 1),
  ...Object.fromEntries(VARIANTS.map((cls) => [`${cls}D`, (l: Lib, d: number[]) => new (l[cls as keyof Lib] as Ctor)(d.slice(2), d[0], normOf(d[1]!))])),
});
Object.assign(EXTRA, {
  BufferAttributeD: (r: Rng) => { const t = r.int(0, 8); const size = r.int(1, 4); return [t, size, r.chance(0.4) ? 1 : 0, ...taValues(r, t, itemValues(r, size))]; },
  InstancedBufferAttributeD: (r: Rng) => { const t = r.int(0, 8); const size = r.int(1, 4); return [t, size, r.chance(0.4) ? 1 : 0, r.int(0, 3), ...taValues(r, t, itemValues(r, size))]; },
  InterleavedBufferD: (r: Rng) => { const t = r.int(0, 8); const stride = r.int(1, 6); return [t, stride, ...taValues(r, t, itemValues(r, stride))]; },
  InstancedInterleavedBufferD: (r: Rng) => { const t = r.int(0, 8); const stride = r.int(1, 6); return [t, stride, r.int(0, 3), ...taValues(r, t, itemValues(r, stride))]; },
  InterleavedBufferAttributeD: (r: Rng) => {
    const t = r.int(0, 8); const stride = r.int(2, 7); const size = r.int(1, Math.min(4, stride)); const offset = r.int(0, stride - size);
    return [t, stride, size, offset, r.chance(0.4) ? 1 : 0, ...taValues(r, t, stride * r.int(0, 4))];
  },
  GLBufferAttributeD: (r: Rng) => [r.pick([5126, 5121, 5123]), r.int(1, 4), r.pick([1, 2, 4]), r.int(0, 9), r.int(0, 2)],
  BufferGeometryD: geometryData,
  InstancedBufferGeometryD: geometryData,
  IndexArg: (r: Rng) => [r.int(0, 3), ...Array.from({ length: r.int(0, 3) * 3 }, () => (r.chance(0.05) ? r.pick([65535, 70000]) : r.int(0, 5)))],
  TArr: (r: Rng) => { const t = r.int(0, 8); return [t, ...taValues(r, t, r.int(0, 12))]; },
  ...Object.fromEntries(VARIANTS.map((cls) => [`${cls}D`, (r: Rng) => { const size = r.int(1, 4); return [size, r.int(0, 2), ...taValues(r, VARIANT_TYPE[cls]!, itemValues(r, size))]; }])),
});
Object.assign(EXTRA_DATA, Object.fromEntries(Object.keys(EXTRA).filter((k) => k.endsWith('D') || k === 'IndexArg' || k === 'TArr').map((k) => [k, EXTRA[k]])));
const UPLOAD_FNS = [function upA(this: { tag?: number }) { this.tag = 1; }, function upB() {}];
Object.assign(KINDS, {
  ba: maker('BufferAttributeD'), iba: maker('InstancedBufferAttributeD'), ib: maker('InterleavedBufferD'), iib: maker('InstancedInterleavedBufferD'),
  ibattr: maker('InterleavedBufferAttributeD'), glba: maker('GLBufferAttributeD'), geo: maker('BufferGeometryD'), igeo: maker('InstancedBufferGeometryD'),
  ...Object.fromEntries(VARIANTS.map((cls) => [`va.${cls}`, maker(`${cls}D`)])),
  idxarg: maker('IndexArg'), tarr2: maker('TArr'),
  bi: (r: Rng) => val(r.chance(0.08) ? r.pick([-1, 99, 1.5, NaN]) : r.int(0, 5)),
  bc: (r: Rng) => val(r.chance(0.1) ? r.pick([4, -1, 7]) : r.int(0, 3)),
  nums: (r: Rng): Spec => ({ k: 'arr', d: Array.from({ length: r.int(0, 8) }, () => (r.chance(0.8) ? r.int(-3, 300) : num(r))) }),
  usage: (r: Rng) => val(r.pick([35044, 35048, 35040, 35045, 0])),
  upfn: (r: Rng) => val(r.pick(UPLOAD_FNS)),
  ibdata: (): Spec => ({ k: 'plain', d: {} }),
  aname: (r: Rng) => val(r.pick(['position', 'normal', 'uv', 'tangent', 'color', 'foo'])),
  gint: (r: Rng) => val(r.chance(0.1) ? r.pick([Infinity, -1, 0.5, NaN]) : r.int(0, 9)),
  indirect: (r: Rng) => val(r.chance(0.5) ? null : { isIndirect: true }),
});

// ---------------------------------------------------------------- snapshots and comparison

const ACCESSORS = ['x', 'y', 'z', 'w', 'order', 'width', 'height', 'alphaTest', 'anisotropy', 'clearcoat', 'diffuseRoughness', 'iridescence', 'dispersion', 'retroreflectivity', 'sheen', 'transmission', 'reflectivity'];

/** Whether `snap` includes the `id` of textures, sources and uniform groups (see `Subject.ids`). */
let COMPARE_IDS = false;

/** Plain-data picture of a value: own enumerable props (in order), key order itself, and accessor values. */
export function snap(v: unknown, seen: WeakSet<object> = new WeakSet()): unknown {
  if (typeof v === 'function') return 'fn';
  if (v === null || typeof v !== 'object') return v;
  if (Array.isArray(v) || ArrayBuffer.isView(v)) return Array.from(v as unknown as ArrayLike<unknown>, (e) => snap(e, seen));
  if (seen.has(v)) return '[cycle]'; // Object3D trees point back at their parents
  seen.add(v);
  const o: Record<string, unknown> = {};
  const keys = Object.keys(v);
  for (const k of keys) if (k !== 'uuid') o[k] = snap((v as Record<string, unknown>)[k], seen);
  for (const a of ACCESSORS) if (a in v && !(a in o)) o[a] = (v as Record<string, unknown>)[a];
  // `id` is a non-enumerable counter value on these classes (both libraries count in lockstep, see the id alignment above); other classes' ids may come from real three on both sides
  const r = v as Record<string, unknown>;
  if (COMPARE_IDS && (r.isTexture || r.isTextureSource || r.isUniformsGroup || r.isMaterial) && !('id' in o)) o.id = r.id;
  o['\0keys'] = keys.join(',');
  seen.delete(v);
  return o;
}

export function firstDiff(a: unknown, b: unknown, path = ''): string | undefined {
  if (typeof a === 'number' && typeof b === 'number') return Object.is(a, b) ? undefined : `${path}: ${a} vs ${b}`;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return Object.is(a, b) ? undefined : `${path}: ${String(a)} vs ${String(b)}`;
  if (Array.isArray(a) !== Array.isArray(b)) return `${path}: array vs object`;
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.join() !== kb.join()) return `${path}: keys [${ka}] vs [${kb}]`;
  for (const k of ka) {
    const d = firstDiff((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k], `${path}.${k}`);
    if (d) return d;
  }
  return undefined;
}

// ---------------------------------------------------------------- operations

export interface Op { method: string; args: Spec[] }
interface Outcome { error?: string; ret: unknown; rel: string; self: unknown; args: unknown[]; slots: unknown; warns: unknown[][]; onChange: number; json: string }

const parseSignatures = (sig: string): string[][] => sig.split('|').map((s) => s.trim().split(/\s+/).filter(Boolean));

function relation(ret: unknown, self: unknown, args: unknown[]): string {
  if (ret === self && self !== undefined) return 'self';
  const i = args.findIndex((a) => a === ret && typeof a === 'object');
  if (i >= 0) return `arg${i}`;
  return typeof ret === 'object' && ret !== null ? 'new' : 'prim';
}

/** Runs `fn` with Math.random and performance.now replaced by deterministic sequences derived from `seed`. */
export function withSeededRandom<T>(seed: number, fn: () => T): T {
  const orig = Math.random;
  const origNow = performance.now;
  const r = new Rng(seed);
  let clock = seed % 10007;
  Math.random = () => r.next();
  performance.now = () => (clock += (seed % 13) + 0.25);
  try { return fn(); } finally { Math.random = orig; performance.now = origNow; }
}

/** Runs `fn` with console.warn silenced (constructor-time deprecation warnings would flood the log). */
export function quietly<T>(fn: () => T): T {
  const warn = console.warn;
  console.warn = () => {};
  try { return fn(); } finally { console.warn = warn; }
}

/** JSON of `v`, or a marker when it is circular (render targets and their textures point at each other). */
function safeJson(v: unknown): string {
  try { return JSON.stringify(v); } catch { return '[circular]'; }
}

/** One implementation's side of a run: a live receiver (instance, or a static owner / function table) plus its onChange counter. */
export class Side {
  readonly counter = { n: 0 };
  /** Values persisting across the steps of this side's run (see the `slot` spec). */
  readonly slots = new Map<string, unknown>();
  readonly self: unknown;
  constructor(readonly lib: Lib, readonly owner: (lib: Lib) => unknown, init: Spec | undefined) {
    this.self = init ? quietly(() => withSeededRandom(1, () => build(lib, init, this.counter))) : owner(lib);
  }
  step(op: Op, seed: number): Outcome {
    // Built under a seeded Math.random too (a different stream than the operation's), so random uuids of argument objects are equal on both sides.
    const args = withSeededRandom(seed ^ 0x9e3779b9, () => op.args.map((a) => build(this.lib, a, undefined, this.slots)));
    const before = this.counter.n;
    const warns: unknown[][] = [];
    const warn = console.warn;
    const logError = console.error;
    console.warn = (...a: unknown[]) => { warns.push(a.map((x) => snap(x))); };
    console.error = (...a: unknown[]) => { warns.push(['[error]', ...a.map((x) => snap(x))]); };
    let ret: unknown;
    let error: string | undefined;
    try {
      ret = withSeededRandom(seed, () => {
        const target = this.self as Record<string, unknown>;
        if (op.method.startsWith('=')) { // `=a.b.c` assigns self.a.b.c
          const path = op.method.slice(1).split('.');
          const key = path.pop()!;
          (path.reduce((o, k) => (o as Record<string, unknown>)[k], target as unknown) as Record<string, unknown>)[key] = args[0];
          return undefined;
        }
        if (op.method.startsWith('?')) return target[op.method.slice(1)]; // reads a property (getter members)
        if (op.method === '[iter]') return [...(target as unknown as Iterable<unknown>)];
        if (op.method.includes('.')) { // a method of a member, e.g. `image.fire` calls `self.image.fire()`
          const path = op.method.split('.');
          const name = path.pop()!;
          const owner = path.reduce((o, k) => (o as Record<string, unknown>)[k], target as unknown) as Record<string, unknown>;
          return (owner[name] as (...a: unknown[]) => unknown).apply(owner, args);
        }
        return (target[op.method] as (...a: unknown[]) => unknown).apply(target, args);
      });
    } catch (e) { error = e instanceof Error ? `${e.name}: ${e.message}` : String(e); } finally { console.warn = warn; console.error = logError; }
    const self = this.self;
    return {
      ...(error !== undefined ? { error } : {}),
      ret: snap(ret), rel: relation(ret, self, args), self: snap(self), args: args.map((a) => snap(a)), slots: [...this.slots.entries()].map(([k, v]) => [k, snap(v)]), warns,
      onChange: this.counter.n - before,
      // seeded: toJSON may name array buffers with fresh uuids (InterleavedBuffer), equal on both sides this way
      json: typeof self === 'object' && self !== null && !ArrayBuffer.isView(self) ? withSeededRandom(seed ^ 0x51ed, () => safeJson(self)) : '',
    };
  }
}

export function compareOutcomes(a: Outcome, b: Outcome): string | undefined {
  return firstDiff(a, b);
}

/** Generate an op for `method` from its signature table entry. */
export function genOp(r: Rng, method: string, sig: string): Op {
  const variants = parseSignatures(sig);
  const kinds = r.pick(variants);
  return { method, args: kinds.map((k) => { const g = KINDS[k]; if (!g) throw new Error(`unknown arg kind ${k}`); return g(r); }) };
}

export interface Subject {
  /** Display name, e.g. "Vector3". */
  name: string;
  /** Spec kind for fresh receivers (`v3`), or null for static/function tables. */
  init: string | null;
  /** Receiver factory for static subjects. */
  owner?: (lib: Lib) => unknown;
  /** method -> signature table, e.g. { add: 'v3', set: 'n n n | n n' }. */
  methods: Record<string, string>;
  /** Class whose every three prototype member must have a table entry (here or in `covered`); omitted for static tables. */
  covers?: string;
  /** Members tested elsewhere (with the reason), exempt from the coverage check. */
  covered?: Record<string, string>;
  /** Compare the `id` counters of textures, sources and uniform groups; only valid when every such object is built by the library under test (not by real three on both sides). */
  ids?: boolean;
  iterations?: number;
  /** Number of random 40-step chains (default 150); lowered for subjects whose arguments are expensive to build. */
  chains?: number;
  beforeEach?: (lib: Lib) => void;
}

const CTX = (s: Subject, seed: number, init: unknown, op: Op) => `${s.name}.${op.method} seed=${seed} init=${JSON.stringify(init)} args=${JSON.stringify(op.args)}`;

function runSequence(s: Subject, seed: number, methods: string[], steps: number): void {
  COMPARE_IDS = s.ids === true;
  const r = new Rng(seed);
  const init = s.init ? KINDS[s.init]!(r) : undefined;
  const real = new Side(REAL, s.owner ?? (() => undefined), init);
  const mine = new Side(LOCUS, s.owner ?? (() => undefined), init);
  for (let i = 0; i < steps; i++) {
    const method = r.pick(methods);
    const op = genOp(r, method, s.methods[method]!);
    const opSeed = r.int(1, 2 ** 31);
    const a = real.step(op, opSeed);
    const b = mine.step(op, opSeed);
    const d = compareOutcomes(a, b);
    expect(d, `${CTX(s, seed, init, op)} step=${i}`).toBeUndefined();
  }
}

/** Asserts every public prototype member of three's class `covers` is in `tested` (or in `covered`, with the reason it is tested elsewhere). */
export function coverage(covers: string, tested: Iterable<string>, covered: Record<string, string> = {}): void {
  const T = (REAL as unknown as Record<string, Ctor>)[covers]!;
  const seen = new Set(tested);
  const missing = Object.getOwnPropertyNames(T.prototype).filter((k) => k !== 'constructor' && !/^is[A-Z]/.test(k) && !seen.has(k) && !(k in covered));
  expect(missing).toEqual([]);
}

/** Registers the per-method and chained differential tests for a subject. */
export function differential(s: Subject): void {
  const iterations = s.iterations ?? 400;
  for (const method of Object.keys(s.methods)) {
    it(`${s.name}.${method} matches three bit-for-bit`, () => {
      s.beforeEach?.(REAL); s.beforeEach?.(LOCUS);
      for (let i = 0; i < iterations; i++) runSequence(s, 1000 + i, [method], 1);
    });
  }
  if (s.covers) {
    it(`${s.name} tests every public member of three's ${s.covers}`, () => {
      coverage(s.covers!, Object.keys(s.methods).map((k) => k.replace(/^[=?]/, '')).filter((k) => !k.includes('.')), s.covered);
    });
  }
  it(`${s.name} random operation chains match three bit-for-bit`, () => {
    s.beforeEach?.(REAL); s.beforeEach?.(LOCUS);
    const methods = Object.keys(s.methods);
    for (let i = 0; i < (s.chains ?? 150); i++) runSequence(s, 777000 + i, methods, 40);
  });
}

/** Asserts our prototype/instance/static surface equals three's: names, key order, arity. */
export function surface(name: string, keysOfInstance = true): void {
  it(`${name} surface (property names, own key order, arities, statics) equals three's`, () => {
    const T = (REAL as unknown as Record<string, Ctor>)[name]!;
    const L = (LOCUS as unknown as Record<string, Ctor>)[name]!;
    const names = (o: object) => Object.getOwnPropertyNames(o).sort();
    expect(names(L.prototype)).toEqual(names(T.prototype));
    expect(names(L).filter((k) => k !== 'prototype')).toEqual(names(T).filter((k) => k !== 'prototype'));
    for (const k of names(T.prototype)) {
      const dt = Object.getOwnPropertyDescriptor(T.prototype, k)!;
      const dl = Object.getOwnPropertyDescriptor(L.prototype, k)!;
      expect(typeof dl.value, k).toBe(typeof dt.value);
      expect(!!dl.get, k).toBe(!!dt.get);
      expect(!!dl.set, k).toBe(!!dt.set);
      expect(dl.enumerable, k).toBe(dt.enumerable);
      if (typeof dt.value === 'function') expect(dl.value.length, `${k}.length`).toBe(dt.value.length);
      else if (!dt.get) expect(dl.value, k).toBe(dt.value);
    }
    expect(L.length, 'constructor.length').toBe(T.length);
    if (keysOfInstance) {
      expect(Object.keys(new L())).toEqual(Object.keys(new T()));
      expect(JSON.stringify(new L())).toBe(JSON.stringify(new T()));
    }
  });
}

/**
 * Asserts a fresh instance of `name` (built with `args`) has three's own keys in three's order, and for every key
 * outside `exempt` the same property descriptor shape (data or accessor, enumerable, configurable, writable).
 */
export function ownKeys(name: string, args: unknown[] = [], exempt: readonly string[] = []): void {
  it(`${name} fresh instance own keys, order and descriptors equal three's`, () => {
    const T = (REAL as unknown as Record<string, Ctor>)[name]!;
    const L = (LOCUS as unknown as Record<string, Ctor>)[name]!;
    const theirs = new T(...args);
    const mine = new L(...args);
    expect(Object.keys(mine)).toEqual(Object.keys(theirs));
    for (const k of Object.keys(theirs)) {
      if (exempt.includes(k)) continue;
      const a = Object.getOwnPropertyDescriptor(theirs, k)!;
      const b = Object.getOwnPropertyDescriptor(mine, k)!;
      expect({ k, accessor: !!b.get, enumerable: b.enumerable, configurable: b.configurable, writable: b.writable }, k).toEqual({ k, accessor: !!a.get, enumerable: a.enumerable, configurable: a.configurable, writable: a.writable });
    }
  });
}
