// Fixtures for the helper differential tests: random helpers built identically from plain number data by each library,
// around randomly placed targets (lights, cameras, boxes, planes, skeletons, meshes) so that target changes, update() and
// world-matrix updates can be replayed on both. Registers the `hp.<Class>` argument kinds and their MAKE / EXTRA recipes.
import { EXTRA, KINDS, LOCUS, MAKE, Rng, num, small, unit3, val } from './diff-harness.ts';
import type { Lib, Spec } from './diff-harness.ts';
import { OMIT, arg, colorArg, colorOf, ctor, optional, place, placement } from './camera-light-fixtures.ts';
import { bonesOf } from './object-fixtures.ts';
import { ArrowHelper } from '../../js/src/helpers/ArrowHelper.ts';
import { AxesHelper } from '../../js/src/helpers/AxesHelper.ts';
import { Box3Helper } from '../../js/src/helpers/Box3Helper.ts';
import { BoxHelper } from '../../js/src/helpers/BoxHelper.ts';
import { CameraHelper } from '../../js/src/helpers/CameraHelper.ts';
import { DirectionalLightHelper } from '../../js/src/helpers/DirectionalLightHelper.ts';
import { GridHelper } from '../../js/src/helpers/GridHelper.ts';
import { HemisphereLightHelper } from '../../js/src/helpers/HemisphereLightHelper.ts';
import { PlaneHelper } from '../../js/src/helpers/PlaneHelper.ts';
import { PointLightHelper } from '../../js/src/helpers/PointLightHelper.ts';
import { PolarGridHelper } from '../../js/src/helpers/PolarGridHelper.ts';
import { SkeletonHelper } from '../../js/src/helpers/SkeletonHelper.ts';
import { SpotLightHelper } from '../../js/src/helpers/SpotLightHelper.ts';

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any -- both libraries' objects are driven through one untyped surface
type Make = (l: Lib, d: number[]) => unknown;

Object.assign(LOCUS, {
  ArrowHelper, AxesHelper, Box3Helper, BoxHelper, CameraHelper, DirectionalLightHelper, GridHelper, HemisphereLightHelper, PlaneHelper, PointLightHelper,
  PolarGridHelper, SkeletonHelper, SpotLightHelper,
});

/** The number data of a `make` spec. */
const specData = (spec: Spec): number[] => (spec as { d: number[] }).d;

/** A length-like number: mostly positive and moderate, sometimes anything. */
const size = (r: Rng): number => (r.chance(0.08) ? num(r) : 0.25 + r.next() * 5);
/** Mostly unit directions, with the +y / -y shortcuts of ArrowHelper.setDirection and its near misses. */
const direction = (r: Rng): number[] => r.pick<number[]>([unit3(r), unit3(r), unit3(r), [0, 1, 0], [0, -1, 0], [0, 0.999999, 0.001], [0, -0.999999, 0.001], [1e-9, 1, 0], [num(r), num(r), num(r)]]);

// ---------------------------------------------------------------- where a helper goes in its target's hierarchy

/** Helper mode: 0 detached, 1 child of its target's parent, 2 child of the topmost ancestor of its target. */
const attach = (helper: Any, target: Any, mode: number): Any => {
  helper.uuid = 'uuid-helper';
  helper.name = 'helper';
  let holder = target.parent;
  if (mode === 2) while (holder !== null && holder.parent !== null) holder = holder.parent;
  if (mode !== 0 && holder !== null) holder.add(helper);
  return helper;
};

// ---------------------------------------------------------------- ArrowHelper, AxesHelper, GridHelper, PolarGridHelper (no target)

/** [dir given, dir(3), origin given, origin(3), length, color(2), headLength, headWidth, placement]. */
const arrowData = (r: Rng): number[] => [
  r.chance(0.2) ? OMIT : 1, ...direction(r), r.chance(0.2) ? OMIT : 1, small(r), small(r), small(r), optional(r, size(r)), ...colorArg(r), optional(r, r.next() * 2), optional(r, r.next()), ...placement(r),
];
const arrowMake: Make = (l, d) => {
  const V3 = ctor(l, 'Vector3');
  return place(l, new (ctor(l, 'ArrowHelper'))(d[0] === OMIT ? undefined : new V3(d[1], d[2], d[3]), d[4] === OMIT ? undefined : new V3(d[5], d[6], d[7]), arg(d, 8), colorOf(l, d, 9), arg(d, 11), arg(d, 12)), d, 13);
};

/** [size, placement]. */
const axesData = (r: Rng): number[] => [optional(r, size(r)), ...placement(r)];
const axesMake: Make = (l, d) => place(l, new (ctor(l, 'AxesHelper'))(arg(d, 0)), d, 1);

/** [size, divisions, color1(2), color2(2), placement]. */
const gridData = (r: Rng): number[] => [optional(r, size(r)), optional(r, r.int(0, 12)), ...colorArg(r), ...colorArg(r), ...placement(r)];
const gridMake: Make = (l, d) => place(l, new (ctor(l, 'GridHelper'))(arg(d, 0), arg(d, 1), colorOf(l, d, 2), colorOf(l, d, 4)), d, 6);

/** [radius, sectors, rings, divisions, color1(2), color2(2), placement]. */
const polarData = (r: Rng): number[] => [optional(r, size(r)), optional(r, r.int(0, 8)), optional(r, r.int(0, 4)), optional(r, r.int(0, 10)), ...colorArg(r), ...colorArg(r), ...placement(r)];
const polarMake: Make = (l, d) => place(l, new (ctor(l, 'PolarGridHelper'))(arg(d, 0), arg(d, 1), arg(d, 2), arg(d, 3), colorOf(l, d, 4), colorOf(l, d, 6)), d, 8);

// ---------------------------------------------------------------- BoxHelper, Box3Helper, PlaneHelper

/** [color(2), object kind (0 none, 1 mesh, 2 mesh in a group with a second mesh, 3 line), object data length, object data..., helper placement]. */
const boxHelperData = (r: Rng): number[] => {
  const kind = r.pick([0, 1, 1, 2, 3]);
  const object = kind === 0 ? [] : (EXTRA[kind === 3 ? 'Line' : 'MeshObj'] as (r: Rng) => number[])(r);
  return [...colorArg(r), kind, object.length, ...object, ...placement(r)];
};
const boxHelperMake: Make = (l, d) => {
  const kind = d[2]!, length = d[3]!;
  const data = d.slice(4, 4 + length);
  let object: Any;
  if (kind === 3) object = (MAKE.Line as Make)(l, data);
  else if (kind >= 1) {
    object = (MAKE.MeshObj as Make)(l, data);
    if (kind === 2) {
      const group = new (ctor(l, 'Group'))();
      group.position.set(1, -2, 0.5);
      group.add(object);
      group.add(new (ctor(l, 'Mesh'))(new (ctor(l, 'SphereGeometry'))(1.5, 6, 4)));
      object = group;
    }
  }
  return place(l, new (ctor(l, 'BoxHelper'))(object, colorOf(l, d, 0)), d, 4 + length);
};

/** [color(2), box (6), placement]. */
const box3HelperData = (r: Rng): number[] => [...colorArg(r), ...specData(KINDS.b3!(r)), ...placement(r)];
const box3HelperMake: Make = (l, d) => place(l, new (ctor(l, 'Box3Helper'))((MAKE.Box3 as Make)(l, d.slice(2, 8)), colorOf(l, d, 0)), d, 8);

/** [plane (4), size, hex kind (2), placement]. */
const planeHelperData = (r: Rng): number[] => [...(r.chance(0.8) ? [...unit3(r), small(r)] : specData(KINDS.pl!(r))), optional(r, size(r)), ...colorArg(r), ...placement(r)];
const planeHelperMake: Make = (l, d) => place(l, new (ctor(l, 'PlaneHelper'))((MAKE.Plane as Make)(l, d.slice(0, 4)), arg(d, 4), colorOf(l, d, 5)), d, 7);

// ---------------------------------------------------------------- CameraHelper

/** [camera class (0 perspective, 1 orthographic, 2 plain), coordinate system (0 WebGL, 1 WebGPU), reversed depth, camera length, camera data...]. */
const CAMERA_CLASSES = ['PerspectiveCamera', 'OrthographicCamera', 'Camera'] as const;
const cameraHelperData = (r: Rng): number[] => {
  const kind = r.int(0, 2);
  const camera = (EXTRA[CAMERA_CLASSES[kind]!] as (r: Rng) => number[])(r);
  return [kind, r.int(0, 1), r.chance(0.3) ? 1 : 0, camera.length, ...camera];
};
const cameraHelperMake: Make = (l, d) => {
  const camera = (MAKE[CAMERA_CLASSES[d[0]!]!] as Make)(l, d.slice(4, 4 + d[3]!)) as Any;
  camera.coordinateSystem = d[1] === 1 ? 2001 : 2000;
  camera._reversedDepth = d[2] === 1;
  return new (ctor(l, 'CameraHelper'))(camera);
};

// ---------------------------------------------------------------- light helpers

/** [light data length, helper mode, size, color(2), light data...]. */
const HEAD = 5;
const lightHelperData = (lightClass: string) => (r: Rng): number[] => {
  const light = (EXTRA[lightClass] as (r: Rng) => number[])(r);
  return [light.length, r.int(0, 2), optional(r, size(r)), ...colorArg(r), ...light];
};
/** The light of a light-helper block, placed in its hierarchy by its own placement data. */
const lightOf = (l: Lib, lightClass: string, d: number[]): Any => (MAKE[lightClass] as Make)(l, d.slice(HEAD, HEAD + d[0]!));
const lightHelperMake = (lightClass: string, helperClass: string, construct: (l: Lib, helper: new (...args: unknown[]) => Any, light: Any, d: number[]) => Any): Make => (l, d) => {
  const light = lightOf(l, lightClass, d);
  return attach(construct(l, ctor(l, helperClass), light, d), light, d[1]!);
};

// ---------------------------------------------------------------- SkeletonHelper

/** [object (0 the skeleton's root group, 1 its first bone), helper mode, skeleton data length, skeleton data...]. */
const skeletonHelperData = (r: Rng): number[] => {
  const skeleton = (EXTRA.SkeletonBones as (r: Rng) => number[])(r);
  return [r.pick([0, 0, 1]), r.int(0, 2), skeleton.length, ...skeleton];
};
const skeletonHelperMake: Make = (l, d) => {
  const { root, bones } = bonesOf(l, d.slice(3, 3 + d[2]!));
  const helper = new (ctor(l, 'SkeletonHelper'))(d[0] === 1 && bones.length > 0 ? bones[0] : root);
  return attach(helper, root, d[1]!);
};

// ---------------------------------------------------------------- registration

const DATA: Record<string, (r: Rng) => number[]> = {
  ArrowHelper: arrowData, AxesHelper: axesData, GridHelper: gridData, PolarGridHelper: polarData, BoxHelper: boxHelperData, Box3Helper: box3HelperData,
  PlaneHelper: planeHelperData, CameraHelper: cameraHelperData, DirectionalLightHelper: lightHelperData('DirectionalLight'),
  HemisphereLightHelper: lightHelperData('HemisphereLight'), PointLightHelper: lightHelperData('PointLight'), SpotLightHelper: lightHelperData('SpotLight'),
  SkeletonHelper: skeletonHelperData,
};
const HELPER_MAKE: Record<string, Make> = {
  ArrowHelper: arrowMake, AxesHelper: axesMake, GridHelper: gridMake, PolarGridHelper: polarMake, BoxHelper: boxHelperMake, Box3Helper: box3HelperMake,
  PlaneHelper: planeHelperMake, CameraHelper: cameraHelperMake, SkeletonHelper: skeletonHelperMake,
  DirectionalLightHelper: lightHelperMake('DirectionalLight', 'DirectionalLightHelper', (l, C, light, d) => new C(light, arg(d, 2), colorOf(l, d, 3))),
  HemisphereLightHelper: lightHelperMake('HemisphereLight', 'HemisphereLightHelper', (l, C, light, d) => new C(light, arg(d, 2), colorOf(l, d, 3))),
  PointLightHelper: lightHelperMake('PointLight', 'PointLightHelper', (l, C, light, d) => new C(light, arg(d, 2), colorOf(l, d, 3))),
  SpotLightHelper: lightHelperMake('SpotLight', 'SpotLightHelper', (l, C, light, d) => new C(light, colorOf(l, d, 3))),
};
Object.assign(EXTRA, DATA);
Object.assign(MAKE, HELPER_MAKE);
for (const cls of Object.keys(DATA)) (KINDS as Record<string, (r: Rng) => Spec>)[`hp.${cls}`] = (r) => ({ k: 'make', cls, d: DATA[cls]!(r) });

/** Argument kinds shared by the helper subjects. */
Object.assign(KINDS, {
  /** A direction for ArrowHelper.setDirection. */
  'hp.dir': (r: Rng): Spec => ({ k: 'obj', cls: 'v3', d: direction(r) }),
  /** An arrow or grid length. */
  'hp.len': (r: Rng): Spec => val(r.chance(0.1) ? r.pick([0, -1, NaN, Infinity, 0.0001]) : r.next() * 5),
  /** A point or offset with moderate coordinates. */
  'hp.v': (r: Rng): Spec => ({ k: 'obj', cls: 'v3', d: [small(r), small(r), small(r)] }),
  /** A moderate coordinate (mostly finite and small, so targets stay in a sensible region). */
  'hp.n': (r: Rng): Spec => val(r.chance(0.04) ? num(r) : small(r)),
  /** A color representation or undefined (what `helper.color` accepts). */
  'hp.col': (r: Rng): Spec => (r.chance(0.25) ? val(undefined) : (KINDS[r.pick(['hex', 'str', 'c'])] as (r: Rng) => Spec)(r)),
  /** A coordinate system constant, sometimes one CameraHelper.update rejects. */
  'hp.cs': (r: Rng): Spec => val(r.chance(0.1) ? 1234 : r.pick([2000, 2001])),
  /** A spot light cone angle. */
  'hp.angle': (r: Rng): Spec => val(r.chance(0.1) ? r.pick([0, Math.PI / 2, -1, NaN]) : r.next() * 1.5),
});

export const HELPER_CLASSES = Object.keys(DATA);
