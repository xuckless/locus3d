// Type-level test (checked by `pnpm typecheck`): the material classes are assignable to @types/three's declarations, and the reverse, up to the pinned gaps below.
// Two gaps affect every class:
//  1. @types/three declares `DecrementStencilOp` as 7283 (the runtime value, and ours, is 7683), so `StencilOp` differs and every type that
//     carries `stencilFail` / `stencilZFail` / `stencilZPass` (all parameters, JSON types and `setValues`) is not assignable in either direction.
//  2. tests/compat/generate.ts imports `three/webgpu`, whose NodeMaterial module augmentation adds node fields (`lightsNode`, ...) to
//     THREE.MeshBasicMaterial & co. for the whole program, so our classes lack those members.
// The pinned statements below carry `@ts-expect-error`; `Shared` re-checks everything else (all members present in both declarations, minus the known-different ones).
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { Material } from './Material.ts';
import { MeshBasicMaterial } from './MeshBasicMaterial.ts';
import { MeshLambertMaterial } from './MeshLambertMaterial.ts';
import { MeshPhongMaterial } from './MeshPhongMaterial.ts';
import { MeshStandardMaterial } from './MeshStandardMaterial.ts';
import { MeshPhysicalMaterial } from './MeshPhysicalMaterial.ts';
import { MeshToonMaterial } from './MeshToonMaterial.ts';
import { MeshNormalMaterial } from './MeshNormalMaterial.ts';
import { MeshMatcapMaterial } from './MeshMatcapMaterial.ts';
import { MeshDepthMaterial } from './MeshDepthMaterial.ts';
import { MeshDistanceMaterial } from './MeshDistanceMaterial.ts';
import { LineBasicMaterial } from './LineBasicMaterial.ts';
import { LineDashedMaterial } from './LineDashedMaterial.ts';
import { PointsMaterial } from './PointsMaterial.ts';
import { SpriteMaterial } from './SpriteMaterial.ts';
import { ShadowMaterial } from './ShadowMaterial.ts';
import { ShaderMaterial } from './ShaderMaterial.ts';
import { RawShaderMaterial } from './RawShaderMaterial.ts';
import type { MaterialJSON, MaterialParameters } from './Material.ts';
import type { MeshBasicMaterialParameters } from './MeshBasicMaterial.ts';
import type { MeshLambertMaterialParameters } from './MeshLambertMaterial.ts';
import type { MeshPhongMaterialParameters } from './MeshPhongMaterial.ts';
import type { MeshStandardMaterialParameters } from './MeshStandardMaterial.ts';
import type { MeshPhysicalMaterialParameters } from './MeshPhysicalMaterial.ts';
import type { MeshToonMaterialParameters } from './MeshToonMaterial.ts';
import type { MeshNormalMaterialParameters } from './MeshNormalMaterial.ts';
import type { MeshMatcapMaterialParameters } from './MeshMatcapMaterial.ts';
import type { MeshDepthMaterialParameters } from './MeshDepthMaterial.ts';
import type { MeshDistanceMaterialParameters } from './MeshDistanceMaterial.ts';
import type { LineBasicMaterialParameters } from './LineBasicMaterial.ts';
import type { LineDashedMaterialParameters } from './LineDashedMaterial.ts';
import type { PointsMaterialParameters } from './PointsMaterial.ts';
import type { SpriteMaterialParameters } from './SpriteMaterial.ts';
import type { ShadowMaterialParameters } from './ShadowMaterial.ts';
import type { ShaderMaterialJSON, ShaderMaterialParameters } from './ShaderMaterial.ts';

type StencilKeys = 'stencilFail' | 'stencilZFail' | 'stencilZPass';
/** A data type without the three stencil-op fields (gap 1). */
type NoStencil<T> = Omit<T, StencilKeys>;
/** Members whose signatures reach the stencil ops through the material itself, its parameters, its JSON or the event target (gap 1). */
type SelfReferring = 'setValues' | 'toJSON' | 'fromJSON' | 'clone' | 'copy' | 'addEventListener' | 'hasEventListener' | 'removeEventListener' | 'dispatchEvent';
/** The members both declarations have, minus the self-referring ones, the stencil fields and our `_attach` hook. */
type Shared<A, B> = Omit<Pick<A, Extract<keyof A, keyof B>>, StencilKeys | SelfReferring | '_attach'>;

/** The keys holding a texture. */
type TextureKeys<T> = { [K in keyof T]: NonNullable<T[K]> extends { isTexture: boolean } ? K : never }[keyof T];
/**
 * `Shared` without the texture-bearing members: the reverse direction of every Texture is a pinned gap (textures/types.test.ts: our Texture reaches a
 * Vector4 with `clampLength`, which @types/three's lacks), so THREE.Texture is not assignable to ours (gap 3).
 */
type SharedNoTextures<A, B> = Omit<Shared<A, B>, TextureKeys<A> | ReverseGapKeys>;
/** Gap 4, reverse direction only: our Euler (`_x`, `_y`, `_z`, `_order`) and UniformsGroup carry members @types/three's declarations omit (math/types.test.ts, core/types.test.ts). */
type ReverseGapKeys = 'envMapRotation' | 'uniformsGroups';

const stencilParams = (_: NoStencil<MaterialParameters>, __: NoStencil<THREE.MaterialParameters>): void => {};

it('Material parameter and JSON types are mutually assignable with @types/three, up to the stencil ops', () => {
  const a: NoStencil<MaterialParameters> = {} satisfies NoStencil<THREE.MaterialParameters>;
  const b: NoStencil<THREE.MaterialParameters> = {} satisfies NoStencil<MaterialParameters>;
  const json: NoStencil<MaterialJSON> = new Material().toJSON() satisfies NoStencil<THREE.MaterialJSON>;
  const theirs: NoStencil<THREE.MaterialJSON> = new THREE.Material().toJSON() satisfies NoStencil<MaterialJSON>;
  const stencil: THREE.MaterialParameters = {
    // @ts-expect-error gap 1: 7683 is not a StencilOp in @types/three
    stencilFail: new Material().stencilFail,
  };
  stencilParams(a, b);
  expect([a, b, json, theirs, stencil]).toHaveLength(5);
});

it('subclass parameter types are mutually assignable with @types/three, up to the stencil ops', () => {
  const meshBasic: NoStencil<MeshBasicMaterialParameters> = {} satisfies NoStencil<THREE.MeshBasicMaterialParameters>;
  const meshBasicBack: NoStencil<THREE.MeshBasicMaterialParameters> = {} satisfies NoStencil<MeshBasicMaterialParameters>;
  const meshLambert: NoStencil<MeshLambertMaterialParameters> = {} satisfies NoStencil<THREE.MeshLambertMaterialParameters>;
  const meshLambertBack: NoStencil<THREE.MeshLambertMaterialParameters> = {} satisfies NoStencil<MeshLambertMaterialParameters>;
  const meshPhong: NoStencil<MeshPhongMaterialParameters> = {} satisfies NoStencil<THREE.MeshPhongMaterialParameters>;
  const meshPhongBack: NoStencil<THREE.MeshPhongMaterialParameters> = {} satisfies NoStencil<MeshPhongMaterialParameters>;
  const meshStandard: NoStencil<MeshStandardMaterialParameters> = {} satisfies NoStencil<THREE.MeshStandardMaterialParameters>;
  const meshStandardBack: NoStencil<THREE.MeshStandardMaterialParameters> = {} satisfies NoStencil<MeshStandardMaterialParameters>;
  const meshPhysical: NoStencil<MeshPhysicalMaterialParameters> = {} satisfies NoStencil<THREE.MeshPhysicalMaterialParameters>;
  const meshPhysicalBack: NoStencil<THREE.MeshPhysicalMaterialParameters> = {} satisfies NoStencil<MeshPhysicalMaterialParameters>;
  const meshToon: NoStencil<MeshToonMaterialParameters> = {} satisfies NoStencil<THREE.MeshToonMaterialParameters>;
  const meshToonBack: NoStencil<THREE.MeshToonMaterialParameters> = {} satisfies NoStencil<MeshToonMaterialParameters>;
  const meshNormal: NoStencil<MeshNormalMaterialParameters> = {} satisfies NoStencil<THREE.MeshNormalMaterialParameters>;
  const meshNormalBack: NoStencil<THREE.MeshNormalMaterialParameters> = {} satisfies NoStencil<MeshNormalMaterialParameters>;
  const meshMatcap: NoStencil<MeshMatcapMaterialParameters> = {} satisfies NoStencil<THREE.MeshMatcapMaterialParameters>;
  const meshMatcapBack: NoStencil<THREE.MeshMatcapMaterialParameters> = {} satisfies NoStencil<MeshMatcapMaterialParameters>;
  const meshDepth: NoStencil<MeshDepthMaterialParameters> = {} satisfies NoStencil<THREE.MeshDepthMaterialParameters>;
  const meshDepthBack: NoStencil<THREE.MeshDepthMaterialParameters> = {} satisfies NoStencil<MeshDepthMaterialParameters>;
  const meshDistance: NoStencil<MeshDistanceMaterialParameters> = {} satisfies NoStencil<THREE.MeshDistanceMaterialParameters>;
  const meshDistanceBack: NoStencil<THREE.MeshDistanceMaterialParameters> = {} satisfies NoStencil<MeshDistanceMaterialParameters>;
  const lineBasic: NoStencil<LineBasicMaterialParameters> = {} satisfies NoStencil<THREE.LineBasicMaterialParameters>;
  const lineBasicBack: NoStencil<THREE.LineBasicMaterialParameters> = {} satisfies NoStencil<LineBasicMaterialParameters>;
  const lineDashed: NoStencil<LineDashedMaterialParameters> = {} satisfies NoStencil<THREE.LineDashedMaterialParameters>;
  const lineDashedBack: NoStencil<THREE.LineDashedMaterialParameters> = {} satisfies NoStencil<LineDashedMaterialParameters>;
  const points: NoStencil<PointsMaterialParameters> = {} satisfies NoStencil<THREE.PointsMaterialParameters>;
  const pointsBack: NoStencil<THREE.PointsMaterialParameters> = {} satisfies NoStencil<PointsMaterialParameters>;
  const sprite: NoStencil<SpriteMaterialParameters> = {} satisfies NoStencil<THREE.SpriteMaterialParameters>;
  const spriteBack: NoStencil<THREE.SpriteMaterialParameters> = {} satisfies NoStencil<SpriteMaterialParameters>;
  const shadow: NoStencil<ShadowMaterialParameters> = {} satisfies NoStencil<THREE.ShadowMaterialParameters>;
  const shadowBack: NoStencil<THREE.ShadowMaterialParameters> = {} satisfies NoStencil<ShadowMaterialParameters>;
  const shader: NoStencil<ShaderMaterialParameters> = {} satisfies NoStencil<THREE.ShaderMaterialParameters>;
  const shaderBack: NoStencil<THREE.ShaderMaterialParameters> = {} satisfies NoStencil<ShaderMaterialParameters>;
  const shaderJson: NoStencil<ShaderMaterialJSON> = new ShaderMaterial().toJSON() satisfies NoStencil<THREE.ShaderMaterialJSON>;
  expect([meshBasic, meshBasicBack, meshLambert, meshLambertBack, meshPhong, meshPhongBack, meshStandard, meshStandardBack, meshPhysical, meshPhysicalBack, meshToon, meshToonBack, meshNormal, meshNormalBack, meshMatcap, meshMatcapBack, meshDepth, meshDepthBack, meshDistance, meshDistanceBack, lineBasic, lineBasicBack, lineDashed, lineDashedBack, points, pointsBack, sprite, spriteBack, shadow, shadowBack, shader, shaderBack, shaderJson]).toHaveLength(33);
});

it('class instances share every common member with @types/three in both directions', () => {
  const material: Shared<THREE.Material, Material> = new Material();
  const materialBack: SharedNoTextures<Material, THREE.Material> = new THREE.Material();
  const meshBasicMaterial: Shared<THREE.MeshBasicMaterial, MeshBasicMaterial> = new MeshBasicMaterial();
  const meshBasicMaterialBack: SharedNoTextures<MeshBasicMaterial, THREE.MeshBasicMaterial> = new THREE.MeshBasicMaterial();
  const meshLambertMaterial: Shared<THREE.MeshLambertMaterial, MeshLambertMaterial> = new MeshLambertMaterial();
  const meshLambertMaterialBack: SharedNoTextures<MeshLambertMaterial, THREE.MeshLambertMaterial> = new THREE.MeshLambertMaterial();
  const meshPhongMaterial: Shared<THREE.MeshPhongMaterial, MeshPhongMaterial> = new MeshPhongMaterial();
  const meshPhongMaterialBack: SharedNoTextures<MeshPhongMaterial, THREE.MeshPhongMaterial> = new THREE.MeshPhongMaterial();
  const meshStandardMaterial: Shared<THREE.MeshStandardMaterial, MeshStandardMaterial> = new MeshStandardMaterial();
  const meshStandardMaterialBack: SharedNoTextures<MeshStandardMaterial, THREE.MeshStandardMaterial> = new THREE.MeshStandardMaterial();
  const meshPhysicalMaterial: Shared<THREE.MeshPhysicalMaterial, MeshPhysicalMaterial> = new MeshPhysicalMaterial();
  const meshPhysicalMaterialBack: SharedNoTextures<MeshPhysicalMaterial, THREE.MeshPhysicalMaterial> = new THREE.MeshPhysicalMaterial();
  const meshToonMaterial: Shared<THREE.MeshToonMaterial, MeshToonMaterial> = new MeshToonMaterial();
  const meshToonMaterialBack: SharedNoTextures<MeshToonMaterial, THREE.MeshToonMaterial> = new THREE.MeshToonMaterial();
  const meshNormalMaterial: Shared<THREE.MeshNormalMaterial, MeshNormalMaterial> = new MeshNormalMaterial();
  const meshNormalMaterialBack: SharedNoTextures<MeshNormalMaterial, THREE.MeshNormalMaterial> = new THREE.MeshNormalMaterial();
  const meshMatcapMaterial: Shared<THREE.MeshMatcapMaterial, MeshMatcapMaterial> = new MeshMatcapMaterial();
  const meshMatcapMaterialBack: SharedNoTextures<MeshMatcapMaterial, THREE.MeshMatcapMaterial> = new THREE.MeshMatcapMaterial();
  const meshDepthMaterial: Shared<THREE.MeshDepthMaterial, MeshDepthMaterial> = new MeshDepthMaterial();
  const meshDepthMaterialBack: SharedNoTextures<MeshDepthMaterial, THREE.MeshDepthMaterial> = new THREE.MeshDepthMaterial();
  const meshDistanceMaterial: Shared<THREE.MeshDistanceMaterial, MeshDistanceMaterial> = new MeshDistanceMaterial();
  const meshDistanceMaterialBack: SharedNoTextures<MeshDistanceMaterial, THREE.MeshDistanceMaterial> = new THREE.MeshDistanceMaterial();
  const lineBasicMaterial: Shared<THREE.LineBasicMaterial, LineBasicMaterial> = new LineBasicMaterial();
  const lineBasicMaterialBack: SharedNoTextures<LineBasicMaterial, THREE.LineBasicMaterial> = new THREE.LineBasicMaterial();
  const lineDashedMaterial: Shared<THREE.LineDashedMaterial, LineDashedMaterial> = new LineDashedMaterial();
  const lineDashedMaterialBack: SharedNoTextures<LineDashedMaterial, THREE.LineDashedMaterial> = new THREE.LineDashedMaterial();
  const pointsMaterial: Shared<THREE.PointsMaterial, PointsMaterial> = new PointsMaterial();
  const pointsMaterialBack: SharedNoTextures<PointsMaterial, THREE.PointsMaterial> = new THREE.PointsMaterial();
  const spriteMaterial: Shared<THREE.SpriteMaterial, SpriteMaterial> = new SpriteMaterial();
  const spriteMaterialBack: SharedNoTextures<SpriteMaterial, THREE.SpriteMaterial> = new THREE.SpriteMaterial();
  const shadowMaterial: Shared<THREE.ShadowMaterial, ShadowMaterial> = new ShadowMaterial();
  const shadowMaterialBack: SharedNoTextures<ShadowMaterial, THREE.ShadowMaterial> = new THREE.ShadowMaterial();
  const shaderMaterial: Shared<THREE.ShaderMaterial, ShaderMaterial> = new ShaderMaterial();
  const shaderMaterialBack: SharedNoTextures<ShaderMaterial, THREE.ShaderMaterial> = new THREE.ShaderMaterial();
  const rawShaderMaterial: Shared<THREE.RawShaderMaterial, RawShaderMaterial> = new RawShaderMaterial();
  const rawShaderMaterialBack: SharedNoTextures<RawShaderMaterial, THREE.RawShaderMaterial> = new THREE.RawShaderMaterial();
  expect([material, materialBack, meshBasicMaterial, meshBasicMaterialBack, meshLambertMaterial, meshLambertMaterialBack, meshPhongMaterial, meshPhongMaterialBack, meshStandardMaterial, meshStandardMaterialBack, meshPhysicalMaterial, meshPhysicalMaterialBack, meshToonMaterial, meshToonMaterialBack, meshNormalMaterial, meshNormalMaterialBack, meshMatcapMaterial, meshMatcapMaterialBack, meshDepthMaterial, meshDepthMaterialBack, meshDistanceMaterial, meshDistanceMaterialBack, lineBasicMaterial, lineBasicMaterialBack, lineDashedMaterial, lineDashedMaterialBack, pointsMaterial, pointsMaterialBack, spriteMaterial, spriteMaterialBack, shadowMaterial, shadowMaterialBack, shaderMaterial, shaderMaterialBack, rawShaderMaterial, rawShaderMaterialBack]).toHaveLength(36);
});

it('class instances: pinned direct assignment gaps', () => {
  // @ts-expect-error gap 1 (setValues carries the stencil ops)
  const material: THREE.Material = new Material();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const meshBasicMaterial: THREE.MeshBasicMaterial = new MeshBasicMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const meshLambertMaterial: THREE.MeshLambertMaterial = new MeshLambertMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const meshPhongMaterial: THREE.MeshPhongMaterial = new MeshPhongMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const meshStandardMaterial: THREE.MeshStandardMaterial = new MeshStandardMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const meshPhysicalMaterial: THREE.MeshPhysicalMaterial = new MeshPhysicalMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const meshToonMaterial: THREE.MeshToonMaterial = new MeshToonMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const meshNormalMaterial: THREE.MeshNormalMaterial = new MeshNormalMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const meshMatcapMaterial: THREE.MeshMatcapMaterial = new MeshMatcapMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops)
  const meshDepthMaterial: THREE.MeshDepthMaterial = new MeshDepthMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops)
  const meshDistanceMaterial: THREE.MeshDistanceMaterial = new MeshDistanceMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const lineBasicMaterial: THREE.LineBasicMaterial = new LineBasicMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const lineDashedMaterial: THREE.LineDashedMaterial = new LineDashedMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const pointsMaterial: THREE.PointsMaterial = new PointsMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const spriteMaterial: THREE.SpriteMaterial = new SpriteMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops) and gap 2
  const shadowMaterial: THREE.ShadowMaterial = new ShadowMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops)
  const shaderMaterial: THREE.ShaderMaterial = new ShaderMaterial();
  // @ts-expect-error gap 1 (setValues carries the stencil ops)
  const rawShaderMaterial: THREE.RawShaderMaterial = new RawShaderMaterial();
  expect([material, meshBasicMaterial, meshLambertMaterial, meshPhongMaterial, meshStandardMaterial, meshPhysicalMaterial, meshToonMaterial, meshNormalMaterial, meshMatcapMaterial, meshDepthMaterial, meshDistanceMaterial, lineBasicMaterial, lineDashedMaterial, pointsMaterial, spriteMaterial, shadowMaterial, shaderMaterial, rawShaderMaterial]).toHaveLength(18);
});

it('Material hooks, events and accessors keep their @types/three shape', () => {
  // hooks typed with @types/three's renderer classes are accepted
  new Material().onBeforeRender = (renderer: THREE.WebGLRenderer) => void renderer;
  new Material().onBeforeCompile = (shader: THREE.WebGLProgramParametersWithUniforms) => void shader;
  const m = new Material();
  m.addEventListener('dispose', (e) => void e.target);
  const t = new THREE.Material();
  t.addEventListener('dispose', (e) => void e.target);
  const physical = new MeshPhysicalMaterial();
  physical.clearcoat = 1;
  physical.reflectivity = 0.5;
  physical.needsUpdate = true;
  const range: [number, number] = physical.iridescenceThicknessRange;
  m.alphaTest = 0.5;
  new THREE.MeshPhysicalMaterial({ clearcoat: 1, sheen: 1, transmission: 0.5, iridescence: 1, dispersion: 1, anisotropy: 1, color: 0xff0000 });
  new MeshPhysicalMaterial({ clearcoat: 1, sheen: 1, transmission: 0.5, iridescence: 1, dispersion: 1, anisotropy: 1, color: 0xff0000 });
  expect(range).toHaveLength(2);
});
