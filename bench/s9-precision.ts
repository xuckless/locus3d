// S9 evidence: runs the same user code against real three@0.187.0, the locus3d position facade (Real storage), and an
// f32-stored variant of the same facade, and reports which Three behaviours f32 storage breaks. Node only, deterministic.
// Usage: tsx bench/s9-precision.ts   (writes bench/results/s9-precision.md)
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import * as THREE from 'three';
import { Real } from '../js/src/abi/abi.ts';
import { Object3D } from '../js/src/core/Object3D.ts';

/** A position-like vector over a typed array, the shape of a memory-backed facade field. */
interface Vec3 { x: number; y: number; z: number }

/** The f32 counterfactual: what the locus3d facade would return if the schema's Real were f32. */
class F32Vector3 implements Vec3 {
  readonly #a = new Float32Array(3);
  get x() { return this.#a[0]!; }
  set x(v) { this.#a[0] = v; }
  get y() { return this.#a[1]!; }
  set y(v) { this.#a[1] = v; }
  get z() { return this.#a[2]!; }
  set z(v) { this.#a[2] = v; }
}

type Storage = 'three' | 'locus3d' | 'f32';
const makeVec: Record<Storage, () => Vec3> = {
  three: () => new THREE.Object3D().position,
  locus3d: () => new Object3D().position,
  f32: () => new F32Vector3(),
};

/** Each scenario is ordinary user code over one position; it returns what the user would observe. */
const SCENARIOS: readonly { name: string; run: (p: Vec3) => string | number | boolean }[] = [
  { name: 'read back `p.x = 0.1`', run: (p) => { p.x = 0.1; return p.x; } },
  { name: 'equality check `p.x === 0.1` after the write', run: (p) => { p.x = 0.1; return p.x === 0.1; } },
  { name: 'JSON of `[x, y, z]` after `set(0.1, 0.2, 0.3)`', run: (p) => { p.x = 0.1; p.y = 0.2; p.z = 0.3; return JSON.stringify([p.x, p.y, p.z]); } },
  { name: 'animation: 1 min at 60 fps of `p.x += 0.016 * 1.3`', run: (p) => { for (let i = 0; i < 3600; i++) p.x += 0.016 * 1.3; return p.x; } },
  { name: 'large world: x = 100000, then 1000 frames of `p.x += 0.001` (distance moved)', run: (p) => { p.x = 100000; for (let i = 0; i < 1000; i++) p.x += 0.001; return p.x - 100000; } },
  { name: 'Vector3.copy(position).distanceTo(target) with target (0.3, 0.4, 0)', run: (p) => { p.x = 0.1; p.y = 0.2; return new THREE.Vector3(p.x, p.y, p.z).distanceTo(new THREE.Vector3(0.3, 0.4, 0)); } },
  { name: 'Vector3.equals after copying a computed position back', run: (p) => { const v = new THREE.Vector3(1 / 3, 2 / 3, Math.PI); p.x = v.x; p.y = v.y; p.z = v.z; return v.equals(new THREE.Vector3(p.x, p.y, p.z)); } },
];

/** Quaternion and matrix behaviours: the same Three math, with components round-tripped through each storage type. */
const roundTrip = (values: readonly number[], storage: 'f64' | 'f32') => Array.from(storage === 'f64' ? Float64Array.from(values) : Float32Array.from(values));
const COMPONENT_SCENARIOS: readonly { name: string; run: (s: 'f64' | 'f32') => string | number | boolean }[] = [
  {
    name: 'quaternion.equals(q) after storing setFromAxisAngle((0,1,0), 0.7)',
    run: (s) => { const q = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), 0.7); return q.equals(new THREE.Quaternion().fromArray(roundTrip(q.toArray(), s))); },
  },
  {
    name: 'quaternion length() unchanged by storing it (q from Euler(0.3, 0.2, 0.1))',
    run: (s) => { const q = new THREE.Quaternion().setFromEuler(new THREE.Euler(0.3, 0.2, 0.1)); return new THREE.Quaternion().fromArray(roundTrip(q.toArray(), s)).length() === q.length(); },
  },
  {
    name: 'matrixWorld.equals(three) for position (1000.1, 0.2, -3.3) rotated 0.7 rad',
    run: (s) => {
      const m = new THREE.Matrix4().compose(new THREE.Vector3(1000.1, 0.2, -3.3), new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), 0.7), new THREE.Vector3(1, 1, 1));
      return m.equals(new THREE.Matrix4().fromArray(roundTrip(m.elements, s)));
    },
  },
  {
    name: 'matrix.decompose() position.x after storing the matrix of x = 0.1',
    run: (s) => {
      const m = new THREE.Matrix4().makeTranslation(0.1, 0, 0);
      const p = new THREE.Vector3();
      new THREE.Matrix4().fromArray(roundTrip(m.elements, s)).decompose(p, new THREE.Quaternion(), new THREE.Vector3());
      return p.x;
    },
  },
];

const show = (v: string | number | boolean) => (typeof v === 'number' ? String(v) : JSON.stringify(v));
const rows: string[][] = [];
let f32Breaks = 0;
let locusBreaks = 0;
for (const s of SCENARIOS) {
  const out = { three: s.run(makeVec.three()), locus3d: s.run(makeVec.locus3d()), f32: s.run(makeVec.f32()) };
  const f32ok = out.f32 === out.three;
  const locusOk = out.locus3d === out.three;
  f32Breaks += f32ok ? 0 : 1;
  locusBreaks += locusOk ? 0 : 1;
  rows.push([s.name, show(out.three), `${show(out.locus3d)}${locusOk ? '' : ' **DIFFERS**'}`, `${show(out.f32)}${f32ok ? '' : ' **DIFFERS**'}`]);
}
for (const s of COMPONENT_SCENARIOS) {
  const three = s.run('f64'); // Three keeps these as JS doubles (Quaternion fields, Matrix4.elements Array)
  const f32 = s.run('f32');
  f32Breaks += f32 === three ? 0 : 1;
  rows.push([s.name, show(three), `${show(three)} (f64 storage)`, `${show(f32)}${f32 === three ? '' : ' **DIFFERS**'}`]);
}

const table = [
  `| scenario | three@0.187.0 | locus3d (Real = ${Real.type}) | f32 storage |`,
  '| --- | --- | --- | --- |',
  ...rows.map((r) => `| ${r.join(' | ')} |`),
].join('\n');
const summary = `f32 storage changes ${f32Breaks} of ${rows.length} observable results; locus3d (Real = ${Real.type}) changes ${locusBreaks}.`;
console.log(`${table}\n\n${summary}`);
const outDir = join(import.meta.dirname, 'results');
mkdirSync(outDir, { recursive: true });
writeFileSync(join(outDir, 's9-precision.md'), `# S9: what users observe with each transform storage type\n\nGenerated by \`tsx bench/s9-precision.ts\`.\n\n${table}\n\n${summary}\n`);
