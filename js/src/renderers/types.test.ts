// Type-level test (checked by `pnpm typecheck`): the render targets and shader uniform helpers are assignable to and from @types/three's declarations.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { WebGLRenderTarget } from './WebGLRenderTarget.ts';
import { WebGL3DRenderTarget } from './WebGL3DRenderTarget.ts';
import { WebGLArrayRenderTarget } from './WebGLArrayRenderTarget.ts';
import { UniformsUtils, cloneUniforms, mergeUniforms, cloneUniformsGroups, getUnlitUniformColorSpace } from './shaders/UniformsUtils.ts';
import { Uniform } from '../core/Uniform.ts';
import { UniformsGroup } from '../core/UniformsGroup.ts';
import type { Texture } from '../textures/Texture.ts';
import { ShaderChunk } from './shaders/ShaderChunk.ts';
import { ShaderLib } from './shaders/ShaderLib.ts';
import { UniformsLib } from './shaders/UniformsLib.ts';

// The reverse direction of the render target classes is a pinned gap: their `scissor` / `viewport` are Vector4, and @types/three's Vector4
// is not assignable to ours (ours has `clampLength`, which @types/three omits; see math/types.test.ts).
it('WebGLRenderTarget <-> THREE.WebGLRenderTarget', () => {
  // (an explicit type argument: inferring it from the @types/three annotation would need THREE.Texture to be assignable to ours)
  const a: THREE.WebGLRenderTarget = new WebGLRenderTarget<Texture>();
  // @ts-expect-error reverse direction: see the note above
  const b: WebGLRenderTarget = new THREE.WebGLRenderTarget();
  expect([a, b]).toHaveLength(2);
});

it('WebGL3DRenderTarget <-> THREE.WebGL3DRenderTarget', () => {
  const a: THREE.WebGL3DRenderTarget = new WebGL3DRenderTarget();
  // @ts-expect-error reverse direction: see the note above
  const b: WebGL3DRenderTarget = new THREE.WebGL3DRenderTarget();
  expect([a, b]).toHaveLength(2);
});

it('WebGLArrayRenderTarget <-> THREE.WebGLArrayRenderTarget', () => {
  // @ts-expect-error @types/three declares `DataArrayTexture.wrapR: boolean`, which the runtime (a wrapping constant) and our types contradict
  const a: THREE.WebGLArrayRenderTarget = new WebGLArrayRenderTarget();
  // @ts-expect-error reverse direction: see the note above, and the wrapR note
  const b: WebGLArrayRenderTarget = new THREE.WebGLArrayRenderTarget();
  expect([a, b]).toHaveLength(2);
});

it('UniformsUtils <-> THREE.UniformsUtils', () => {
  const a: typeof THREE.UniformsUtils = UniformsUtils;
  const b: typeof UniformsUtils = THREE.UniformsUtils;
  const uniforms = { time: new Uniform(1), map: { value: null } };
  const cloned: typeof uniforms = cloneUniforms(uniforms);
  const merged: { [uniform: string]: THREE.IUniform } = mergeUniforms([uniforms, THREE.UniformsLib.common]);
  // @types/three's UniformsGroup omits `name` (see core/types.test.ts), so ours is what cloneUniformsGroups takes
  const groups: THREE.UniformsGroup[] = cloneUniformsGroups([new UniformsGroup()]);
  const space: string = getUnlitUniformColorSpace({ getRenderTarget: () => null, outputColorSpace: THREE.SRGBColorSpace });
  // a real renderer satisfies the structural shape getUnlitUniformColorSpace reads
  const fromRenderer: (renderer: THREE.WebGLRenderer) => string = getUnlitUniformColorSpace;
  expect([a, b, cloned, merged, groups, space, fromRenderer]).toHaveLength(7);
});

// The shader objects follow the r187 runtime and source; @types/three 0.187.0 lags them in the keys pinned below.
it('ShaderChunk <-> THREE.ShaderChunk', () => {
  // @ts-expect-error @types/three still declares distanceRGBA_vert / distanceRGBA_frag, which r187 no longer has
  const a: typeof THREE.ShaderChunk = ShaderChunk;
  // @ts-expect-error @types/three lacks batching_vertex, morphinstance_vertex, distance_vert and distance_frag, which r187 has
  const b: typeof ShaderChunk = THREE.ShaderChunk;
  expect([a, b]).toHaveLength(2);
});

it('ShaderLib <-> THREE.ShaderLib', () => {
  const a: typeof THREE.ShaderLib = ShaderLib;
  // @ts-expect-error @types/three omits the toon and backgroundCube programs, which r187 has
  const b: typeof ShaderLib = THREE.ShaderLib;
  expect([a, b]).toHaveLength(2);
});

it('UniformsLib <-> THREE.UniformsLib', () => {
  // @ts-expect-error @types/three names envmap.refractRatio; r187 (and this port) name it refractionRatio
  const a: typeof THREE.UniformsLib = UniformsLib;
  // @ts-expect-error @types/three types the null uniform values as unknown; this port keeps three's null literal types
  const b: typeof UniformsLib = THREE.UniformsLib;
  expect([a, b]).toHaveLength(2);
});
