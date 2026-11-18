// Fixtures for the camera and light differential tests: random cameras, lights and shadows, built identically from plain
// number data by each library, placed detached or inside a Group / Scene hierarchy with varied transforms and updates.
// Registers the `cm.<Class>` and `lt.<Class>` argument kinds and their MAKE / EXTRA recipes in the shared harness tables.
import { EXTRA, KINDS, MAKE, Rng, maker, num, small, val } from './diff-harness.ts';
import type { Lib, Spec } from './diff-harness.ts';

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any -- both libraries' objects are driven through one untyped surface
type Make = (l: Lib, d: number[]) => unknown;

/** The library's class `name`. */
export const ctor = (l: Lib, name: string): new (...args: unknown[]) => Any => (l as unknown as Record<string, new (...args: unknown[]) => Any>)[name]!;

/** Marks a constructor argument that is left out (so the default applies). */
export const OMIT = -9999;
export const arg = (d: number[], i: number): number | undefined => (d[i] === OMIT ? undefined : d[i]);

// ---------------------------------------------------------------- placement

/** [mode, own TRS(9), parent TRS(9), grandparent TRS(9), update]: mode 0 detached, 1 in a Group, 2 in a Group in a Scene. */
export const PLACEMENT = 29;
export const trs = (r: Rng): number[] => [
  small(r), small(r), small(r), r.next() * 6 - 3, r.next() * 6 - 3, r.next() * 6 - 3,
  ...Array.from({ length: 3 }, () => (r.chance(0.6) ? 1 : 0.25 + r.next() * 2)),
];
export const placement = (r: Rng): number[] => [r.int(0, 2), ...trs(r), ...trs(r), ...trs(r), r.int(0, 2)];

export const setTRS = (o: Any, d: number[], at: number): void => {
  o.position.set(d[at], d[at + 1], d[at + 2]);
  o.rotation.set(d[at + 3], d[at + 4], d[at + 5]);
  o.scale.set(d[at + 6], d[at + 7], d[at + 8]);
};

/** Puts `object` at its transform and, for modes 1 and 2, inside Group `a` (and Scene `r`); then updates the root as `update` says. */
export const place = (l: Lib, object: Any, d: number[], at: number): Any => {
  const mode = d[at]!;
  object.uuid = 'uuid-object';
  object.name = 'object';
  setTRS(object, d, at + 1);
  let root = object;
  if (mode >= 1) {
    const a = new (ctor(l, 'Group'))();
    a.uuid = 'uuid-a';
    a.name = 'a';
    setTRS(a, d, at + 10);
    a.add(object);
    root = a;
  }
  if (mode === 2) {
    const r = new (ctor(l, 'Scene'))();
    r.uuid = 'uuid-r';
    r.name = 'r';
    setTRS(r, d, at + 19);
    r.add(root);
    root = r;
  }
  const update = d[at + 28]!;
  if (update === 1) root.updateMatrixWorld(false);
  else if (update === 2) root.updateMatrixWorld(true);
  return object;
};

// ---------------------------------------------------------------- cameras

export const optional = (r: Rng, value: number): number => (r.chance(0.2) ? OMIT : value);
const wild = (r: Rng, value: number): number => (r.chance(0.05) ? num(r) : value);

const perspectiveArgs = (r: Rng): number[] => [
  optional(r, wild(r, 10 + r.next() * 140)), optional(r, wild(r, 0.2 + r.next() * 4)), optional(r, wild(r, 0.01 + r.next() * 2)), optional(r, wild(r, 5 + r.next() * 500)),
];
const orthographicArgs = (r: Rng): number[] => [
  optional(r, wild(r, -1 - r.next() * 10)), optional(r, wild(r, 1 + r.next() * 10)), optional(r, wild(r, 1 + r.next() * 10)),
  optional(r, wild(r, -1 - r.next() * 10)), optional(r, wild(r, r.next())), optional(r, wild(r, 5 + r.next() * 500)),
];

const CAMERA_DATA: Record<string, (r: Rng) => number[]> = {
  Camera: (r) => placement(r),
  PerspectiveCamera: (r) => [...perspectiveArgs(r), ...placement(r)],
  OrthographicCamera: (r) => [...orthographicArgs(r), ...placement(r)],
  ArrayCamera: (r) => [r.chance(0.2) ? -1 : r.int(0, 3), ...perspectiveArgs(r), ...perspectiveArgs(r), ...perspectiveArgs(r), ...placement(r)],
};

const CAMERA_MAKE: Record<string, Make> = {
  Camera: (l, d) => place(l, new (ctor(l, 'Camera'))(), d, 0),
  PerspectiveCamera: (l, d) => place(l, new (ctor(l, 'PerspectiveCamera'))(arg(d, 0), arg(d, 1), arg(d, 2), arg(d, 3)), d, 4),
  OrthographicCamera: (l, d) => place(l, new (ctor(l, 'OrthographicCamera'))(arg(d, 0), arg(d, 1), arg(d, 2), arg(d, 3), arg(d, 4), arg(d, 5)), d, 6),
  ArrayCamera: (l, d) => {
    const subs = Array.from({ length: Math.max(d[0]!, 0) }, (_, i) => new (ctor(l, 'PerspectiveCamera'))(arg(d, 1 + 4 * i), arg(d, 2 + 4 * i), arg(d, 3 + 4 * i), arg(d, 4 + 4 * i)));
    return place(l, new (ctor(l, 'ArrayCamera'))(d[0]! < 0 ? undefined : subs), d, 13);
  },
  StereoCamera: (l, d) => {
    const stereo = new (ctor(l, 'StereoCamera'))();
    stereo.aspect = d[0];
    stereo.eyeSep = d[1];
    return stereo;
  },
};

Object.assign(EXTRA, { ...CAMERA_DATA, StereoCamera: (r: Rng) => [0.2 + r.next() * 3, 0.01 + r.next() * 0.2] });
Object.assign(MAKE, CAMERA_MAKE);
for (const cls of Object.keys(CAMERA_MAKE)) (KINDS as Record<string, (r: Rng) => Spec>)[`cm.${cls}`] = maker(cls);

// ---------------------------------------------------------------- lights and shadows

/** [kind, value]: 0 omitted, 1 hex number, 2 style string, 3 Color object. */
export const colorArg = (r: Rng): number[] => [r.int(0, 3), r.int(0, 0xffffff)];
const STYLES = ['red', '#ff8800', 'rebeccapurple', 'notacolor'];
export const colorOf = (l: Lib, d: number[], at: number): unknown => {
  switch (d[at]) {
    case 0: return undefined;
    case 1: return d[at + 1];
    case 2: return STYLES[d[at + 1]! % STYLES.length];
    default: return new (ctor(l, 'Color'))(d[at + 1]);
  }
};
const intensityArg = (r: Rng): number => optional(r, wild(r, r.chance(0.5) ? r.int(0, 5) : r.next() * 3));

/** Optional target placement of lights with a target: [position(3), mode (0 leave, 1 add to the light's parent, 2 add and update)]. */
const targetData = (r: Rng): number[] => [small(r), small(r), small(r), r.int(0, 2)];
const aimTarget = (light: Any, d: number[], at: number): Any => {
  const target = light.target;
  target.position.set(d[at], d[at + 1], d[at + 2]);
  if (d[at + 3]! >= 1 && light.parent !== null) light.parent.add(target);
  if (d[at + 3] === 2) target.updateMatrixWorld(true);
  return light;
};

const LIGHT_DATA: Record<string, (r: Rng) => number[]> = {
  Light: (r) => [...colorArg(r), intensityArg(r), ...placement(r)],
  AmbientLight: (r) => [...colorArg(r), intensityArg(r), ...placement(r)],
  DirectionalLight: (r) => [...colorArg(r), intensityArg(r), ...targetData(r), ...placement(r)],
  HemisphereLight: (r) => [...colorArg(r), ...colorArg(r), intensityArg(r), ...placement(r)],
  PointLight: (r) => [...colorArg(r), intensityArg(r), optional(r, r.int(0, 100)), optional(r, r.int(0, 3)), ...placement(r)],
  SpotLight: (r) => [...colorArg(r), intensityArg(r), optional(r, r.int(0, 100)), optional(r, r.next() * 1.5), optional(r, r.next()), optional(r, r.int(0, 3)), ...targetData(r), ...placement(r)],
  RectAreaLight: (r) => [...colorArg(r), intensityArg(r), optional(r, r.int(1, 20)), optional(r, r.int(1, 20)), ...placement(r)],
  LightProbe: (r) => [r.chance(0.3) ? 0 : 1, ...Array.from({ length: 27 }, () => small(r)), intensityArg(r), ...placement(r)],
};

const LIGHT_MAKE: Record<string, Make> = {
  Light: (l, d) => place(l, new (ctor(l, 'Light'))(colorOf(l, d, 0), arg(d, 2)), d, 3),
  AmbientLight: (l, d) => place(l, new (ctor(l, 'AmbientLight'))(colorOf(l, d, 0), arg(d, 2)), d, 3),
  DirectionalLight: (l, d) => aimTarget(place(l, new (ctor(l, 'DirectionalLight'))(colorOf(l, d, 0), arg(d, 2)), d, 7), d, 3),
  HemisphereLight: (l, d) => place(l, new (ctor(l, 'HemisphereLight'))(colorOf(l, d, 0), colorOf(l, d, 2), arg(d, 4)), d, 5),
  PointLight: (l, d) => place(l, new (ctor(l, 'PointLight'))(colorOf(l, d, 0), arg(d, 2), arg(d, 3), arg(d, 4)), d, 5),
  SpotLight: (l, d) => aimTarget(place(l, new (ctor(l, 'SpotLight'))(colorOf(l, d, 0), arg(d, 2), arg(d, 3), arg(d, 4), arg(d, 5), arg(d, 6)), d, 11), d, 7),
  RectAreaLight: (l, d) => place(l, new (ctor(l, 'RectAreaLight'))(colorOf(l, d, 0), arg(d, 2), arg(d, 3), arg(d, 4)), d, 5),
  LightProbe: (l, d) => {
    const sh = new (ctor(l, 'SphericalHarmonics3'))();
    sh.coefficients.forEach((c: Any, i: number) => c.set(d[1 + 3 * i], d[2 + 3 * i], d[3 + 3 * i]));
    return place(l, new (ctor(l, 'LightProbe'))(d[0] === 0 ? undefined : sh, arg(d, 28)), d, 29);
  },
};

/** [mapSize x, y, bias, normalBias, radius, blurSamples, intensity, autoUpdate, needsUpdate, camera class (LightShadow only)]. */
const shadowData = (r: Rng): number[] => [r.pick([64, 128, 512, 1024]), r.pick([64, 128, 512, 1024]), small(r), small(r), small(r), r.int(1, 16), r.next(), r.int(0, 1), r.int(0, 1), r.int(0, 1)];
const tune = (shadow: Any, d: number[]): Any => {
  shadow.mapSize.set(d[0], d[1]);
  shadow.bias = d[2];
  shadow.normalBias = d[3];
  shadow.radius = d[4];
  shadow.blurSamples = d[5];
  shadow.intensity = d[6];
  shadow.autoUpdate = d[7] === 1;
  shadow.needsUpdate = d[8] === 1;
  return shadow;
};

const SHADOW_MAKE: Record<string, Make> = {
  LightShadow: (l, d) => tune(new (ctor(l, 'LightShadow'))(d[9] === 1 ? new (ctor(l, 'PerspectiveCamera'))() : new (ctor(l, 'OrthographicCamera'))()), d),
  DirectionalLightShadow: (l, d) => tune(new (ctor(l, 'DirectionalLightShadow'))(), d),
  SpotLightShadow: (l, d) => {
    const shadow = tune(new (ctor(l, 'SpotLightShadow'))(), d);
    shadow.focus = 0.5 + d[6]!;
    shadow.aspect = 0.5 + d[4]! % 2;
    return shadow;
  },
  PointLightShadow: (l, d) => tune(new (ctor(l, 'PointLightShadow'))(), d),
};

Object.assign(EXTRA, { ...LIGHT_DATA, ...Object.fromEntries(Object.keys(SHADOW_MAKE).map((c) => [c, shadowData])) });
Object.assign(MAKE, LIGHT_MAKE, SHADOW_MAKE);
for (const cls of [...Object.keys(LIGHT_MAKE), ...Object.keys(SHADOW_MAKE)]) (KINDS as Record<string, (r: Rng) => Spec>)[`lt.${cls}`] = maker(cls);

/** Argument kinds shared by camera and light subjects. */
Object.assign(KINDS, {
  /** A view offset object (or null), cloned per library. */
  viewobj: (r: Rng): Spec => (r.chance(0.3) ? val(null) : { k: 'json', v: { enabled: r.chance(0.7), fullWidth: r.int(1, 4000), fullHeight: r.int(1, 4000), offsetX: r.int(0, 2000), offsetY: r.int(0, 2000), width: r.int(1, 2000), height: r.int(1, 2000) } }),
  /** A pixel count, mostly positive integers. */
  px: (r: Rng): Spec => val(r.chance(0.1) ? r.pick([0, -1, 0.5, NaN, Infinity]) : r.int(1, 4000)),
  /** A distance in front of a camera. */
  dist: (r: Rng): Spec => val(r.chance(0.1) ? r.pick([0, -1, NaN, Infinity]) : r.next() * 50),
  /** A focal length in millimetres. */
  focal: (r: Rng): Spec => val(r.chance(0.1) ? r.pick([0, -1, NaN, Infinity]) : 5 + r.next() * 200),
  /** A shadow viewport index. */
  vpi: (r: Rng): Spec => val(r.int(0, 2)),
  /** An optional viewport (Vector4) argument of LightShadow._updateMatrix. */
  vpo: (r: Rng): Spec => (r.chance(0.5) ? val(undefined) : (KINDS.v4 as (r: Rng) => Spec)(r)),
  /** null or a plain object standing for a node / texture-free value. */
  nulobj: (r: Rng): Spec => (r.chance(0.5) ? val(null) : { k: 'json', v: { isNode: true } }),
  /** An optional sub-camera list for ArrayCamera.cameras. */
  camlist: (r: Rng): Spec => ({ k: 'list', cls: 'Object3D', ds: Array.from({ length: r.int(0, 2) }, () => []) }),
});
