// Shape check for V8: every facade class of the `locus3d` entry must give fresh instances fast properties and one
// shared hidden class (map), as must the engine-tracked objects they own (transforms, layers, drawRange). Per-instance
// closure accessors or redefined data properties silently break both and cost heap and write speed (TODO Phase 1).
// Run: node --allow-natives-syntax --import tsx tools/check-fast-properties.ts (pnpm check:shapes; also js/src/core/fast-properties.test.ts).
import * as L from '../js/src/index.ts';

/** Constructor arguments for classes that cannot be built without them; every other export is built with none. */
const ARGS: Record<string, () => unknown[]> = {
  BufferAttribute: () => [new Float32Array(6), 3],
  InstancedBufferAttribute: () => [new Float32Array(6), 3],
  InterleavedBuffer: () => [new Float32Array(6), 3],
  InstancedInterleavedBuffer: () => [new Float32Array(6), 3],
  InterleavedBufferAttribute: () => [new L.InterleavedBuffer(new Float32Array(6), 3), 3, 0],
  GLBufferAttribute: () => [{}, 5126, 3, 4, 2],
  InstancedMesh: () => [undefined, undefined, 2],
  BatchedMesh: () => [4, 100],
  PropertyBinding: () => [new L.Object3D(), '.position'],
  AnimationAction: () => [new L.AnimationMixer(new L.Object3D()), new L.AnimationClip('c', 1, [])],
  CameraHelper: () => [new L.PerspectiveCamera()],
  DirectionalLightHelper: () => [new L.DirectionalLight()],
  HemisphereLightHelper: () => [new L.HemisphereLight(), 1],
  PointLightHelper: () => [new L.PointLight(), 1],
  SpotLightHelper: () => [new L.SpotLight()],
  SkeletonHelper: () => [new L.Bone()],
  CompressedCubeTexture: () => [Array.from({ length: 6 }, () => ({ width: 1, height: 1 }))],
  KeyframeTrack: () => ['a.x', [0], [0]],
  NumberKeyframeTrack: () => ['a.x', [0], [0]],
  BooleanKeyframeTrack: () => ['a.visible', [0], [true]],
  StringKeyframeTrack: () => ['a.name', [0], ['n']],
  ColorKeyframeTrack: () => ['a.color', [0], [0, 0, 0]],
  VectorKeyframeTrack: () => ['a.position', [0], [0, 0, 0]],
  QuaternionKeyframeTrack: () => ['a.quaternion', [0], [0, 0, 0, 1]],
  ...Object.fromEntries(['Interpolant', 'LinearInterpolant', 'DiscreteInterpolant', 'CubicInterpolant', 'BezierInterpolant', 'QuaternionLinearInterpolant']
    .map((c) => [c, () => [new Float32Array(2), new Float32Array(8), 4]])),
  ...Object.fromEntries(['Int8', 'Uint8', 'Uint8Clamped', 'Int16', 'Uint16', 'Int32', 'Uint32', 'Float16', 'Float32'].map((t) => [`${t}BufferAttribute`, () => [[1, 2, 3], 3]])),
};

/**
 * Exports that are not built here, with the reason. Everything else that is a class must be constructible and pass.
 * Kept short on purpose: an entry is a decision, not a way to silence a failure.
 */
const SKIP: Record<string, string> = {
  WebGLRenderer: 'needs a DOM canvas (one per page; checked by the runtime tests)',
  WebGPURenderer: 'needs a DOM canvas',
  CanvasTexture: 'needs a canvas',
  VideoTexture: 'needs a video element',
  VideoFrameTexture: 'needs a VideoFrame',
  HTMLTexture: 'needs a DOM element',
  AudioListener: 'needs WebAudio',
  Audio: 'needs WebAudio',
  PositionalAudio: 'needs WebAudio',
  AudioAnalyser: 'needs WebAudio',
};

declare function hasFast(o: unknown): boolean;
declare function sameMap(a: unknown, b: unknown): boolean;
// eslint-disable-next-line @typescript-eslint/no-implied-eval -- the natives syntax only parses inside Function bodies here
const fast = new Function('o', 'return %HasFastProperties(o)') as typeof hasFast;
const same = new Function('a', 'b', 'return %HaveSameMap(a, b)') as typeof sameMap;

/** Engine-tracked members whose own shape matters too (when an instance has them). */
const MEMBERS = ['position', 'quaternion', 'scale', 'layers', 'drawRange'] as const;

const isClass = (v: unknown): v is new (...a: unknown[]) => object =>
  typeof v === 'function' && /^class\b/.test(Function.prototype.toString.call(v));

const failures: string[] = [];
// Negative control: redefining a data property as a closure accessor (the old Mesh pattern) must be detected.
const control = { a: 1, b: 2 };
Object.defineProperty(control, 'a', { get: () => 1, set: () => {}, enumerable: true, configurable: true });
if (fast(control)) failures.push('negative control: a redefined object still reports fast properties (check is broken)');
let checked = 0;
for (const [name, value] of Object.entries(L)) {
  if (!isClass(value) || name in SKIP) continue;
  const args = ARGS[name] ?? (() => []);
  let a: Record<string, unknown>;
  let b: Record<string, unknown>;
  try {
    a = new value(...args()) as Record<string, unknown>;
    b = new value(...args()) as Record<string, unknown>;
  } catch (e) {
    failures.push(`${name}: could not be constructed (${e instanceof Error ? e.message : String(e)}); give it ARGS or a SKIP reason`);
    continue;
  }
  checked++;
  if (!fast(a)) failures.push(`${name}: instance is in dictionary mode`);
  else if (!same(a, b)) failures.push(`${name}: two fresh instances have different maps`);
  for (const m of MEMBERS) {
    const x = a[m];
    const y = b[m];
    if (typeof x !== 'object' || x === null) continue;
    if (!fast(x)) failures.push(`${name}.${m}: in dictionary mode`);
    else if (!same(x, y)) failures.push(`${name}.${m}: two fresh instances have different maps`);
  }
}

if (checked < 100) failures.push(`only ${checked} classes checked; the export scan is broken`);
for (const f of failures) console.error(`FAIL ${f}`);
console.log(`fast-properties: ${checked} classes checked, ${failures.length} failures`);
process.exit(failures.length === 0 ? 0 : 1);
