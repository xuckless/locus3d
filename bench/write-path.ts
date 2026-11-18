// Main-thread write path without a GPU, in node: N Object3Ds under a Scene, bound to fake engine memory and committed
// by the real FrameCommit (tests/runtime/unit/fake-memory.ts; the engine does not run), vs three's Object3D with
// scene.updateMatrixWorld() as its render-side work. Prints writes ms, render() ms with every position changed and with
// nothing changed, and JS heap per object. Quick evidence for facade changes; `pnpm bench` is the real-browser number.
// Usage: pnpm bench:write [--objects=100000] [--frames=60] [--libs=locus3d,three] [--class=Object3D|Mesh]
// (`Mesh`: every object a Mesh sharing one geometry and material, as in the S4 browser bench).
import * as THREE from 'three';
import { Commit_Buffer } from '../js/src/abi/abi.ts';
import { OrthographicCamera } from '../js/src/cameras/OrthographicCamera.ts';
import { BufferGeometry } from '../js/src/core/BufferGeometry.ts';
import { Object3D } from '../js/src/core/Object3D.ts';
import { MeshBasicMaterial } from '../js/src/materials/MeshBasicMaterial.ts';
import { Mesh } from '../js/src/objects/Mesh.ts';
import { defaultFrameParams, FrameCommit, type FrameParams } from '../js/src/renderers/frame-commit.ts';
import { channelWords, consumeCommits, FrameCommitter } from '../js/src/runtime/frame-protocol.ts';
import { RecordStore } from '../js/src/runtime/records.ts';
import type { Runtime } from '../js/src/runtime/runtime.ts';
import { Scene } from '../js/src/scenes/Scene.ts';
import { FAKE_ADDRESSES, fakeEngine } from '../tests/runtime/unit/fake-memory.ts';

const arg = (name: string) => process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3);
const N = Number(arg('objects') ?? 100_000);
const FRAMES = Number(arg('frames') ?? 60);
const WARMUP = 15;
const libs = (arg('libs') ?? 'locus3d,three').split(',');
const CLASS = arg('class') ?? 'Object3D';
if (CLASS !== 'Object3D' && CLASS !== 'Mesh') throw new Error(`--class must be Object3D or Mesh, not ${CLASS}`);
const gc = (globalThis as { gc?: () => void }).gc;
if (gc === undefined) throw new Error('run with node --expose-gc (pnpm bench:write does)');

type Positioned = { position: { x: number; set(x: number, y: number, z: number): unknown } };
interface Lib {
  /** A new object of the benchmarked class (Mesh: one shared geometry and material). */
  create: () => Positioned;
  Scene: new () => { add(o: unknown): unknown };
  camera: () => unknown;
  render: (scene: unknown, camera: unknown) => void;
}

/** A Runtime stand-in over fake engine memory whose commits are consumed at once (as the scene-graph unit test does). */
const fakeRuntime = (): Runtime => {
  const engine = fakeEngine(2 ** 31);
  const store = new RecordStore(engine.mem, FAKE_ADDRESSES);
  store.onRequest = () => engine.grow();
  const ch = channelWords(engine.mem.buffer, FAKE_ADDRESSES);
  const committer = new FrameCommitter(ch);
  return {
    records: store, mode: 'main-single', state: 'ready',
    beginCommit: () => committer.begin(),
    bufferAddress: (i: number) => ch.buffers[i]!,
    publish: (i: number) => {
      const id = committer.publish(i);
      consumeCommits(ch, (b) => {
        for (const f of [Commit_Buffer.fields.matrix_count, Commit_Buffer.fields.update_count]) store.u32[(ch.buffers[b]! + f.offset) / 4] = 0;
        return ch.i32[ch.commits[b]!]!;
      });
      return id;
    },
    poolGrown: async () => {},
  } as unknown as Runtime;
};

const PARAMS: FrameParams = defaultFrameParams();

const LIBS: Record<string, () => Lib> = {
  locus3d: () => {
    const frames = new FrameCommit(fakeRuntime());
    const geometry = new BufferGeometry();
    const material = new MeshBasicMaterial();
    const create = CLASS === 'Mesh' ? () => new Mesh(geometry, material) : () => new Object3D();
    return { create, Scene, camera: () => new OrthographicCamera(), render: (s, c) => frames.render(s as Scene, c as OrthographicCamera, PARAMS) };
  },
  three: () => ({
    create: CLASS === 'Mesh' ? ((g, m) => () => new THREE.Mesh(g, m))(new THREE.BufferGeometry(), new THREE.MeshBasicMaterial()) : () => new THREE.Object3D(),
    Scene: THREE.Scene, camera: () => new THREE.OrthographicCamera(),
    render: (s, c) => { (s as THREE.Scene).updateMatrixWorld(); (c as THREE.Camera).updateMatrixWorld(); },
  }),
};

type Objects = readonly { position: { x: number; set(x: number, y: number, z: number): unknown } }[];
const WRITES: Record<string, (objects: Objects, phase: number) => void> = {
  x: (objects, p) => { for (let i = 0; i < objects.length; i++) objects[i]!.position.x = i * 1e-6 + p; },
  set: (objects, p) => { for (let i = 0; i < objects.length; i++) objects[i]!.position.set(i * 1e-6 + p, 1, 0); },
  add: (objects, p) => { const d = p > 0.005 ? -1e-4 : 1e-4; for (let i = 0; i < objects.length; i++) objects[i]!.position.x += d; },
};

const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[xs.length >> 1]!;
const ms = (x: number) => x.toFixed(2);

const rows: string[][] = [];
for (const name of libs) {
  const lib = LIBS[name]!();
  gc();
  const before = process.memoryUsage().heapUsed;
  const scene = new lib.Scene();
  const camera = lib.camera();
  const objects = Array.from({ length: N }, (_, i) => {
    const o = lib.create();
    o.position.set(i * 1e-6, 0, 0);
    scene.add(o);
    return o;
  });
  lib.render(scene, camera);
  gc();
  const heapPerObject = (process.memoryUsage().heapUsed - before) / N;
  for (const [write, fn] of Object.entries(WRITES)) {
    const writeMs: number[] = [];
    const renderMs: number[] = [];
    for (let f = 0; f < WARMUP + FRAMES; f++) {
      const a = performance.now();
      fn(objects, (f % 100) * 1e-4);
      const b = performance.now();
      lib.render(scene, camera);
      const c = performance.now();
      if (f >= WARMUP) { writeMs.push(b - a); renderMs.push(c - b); }
    }
    const idleMs: number[] = [];
    for (let f = 0; f < FRAMES; f++) {
      const b = performance.now();
      lib.render(scene, camera);
      idleMs.push(performance.now() - b);
    }
    rows.push([name, write, ms(median(writeMs)), ms(median(renderMs)), ms(median(idleMs)), heapPerObject.toFixed(0)]);
    console.log(rows.at(-1)!.join('  '));
  }
}
const line = (cells: readonly string[]) => `| ${cells.join(' | ')} |`;
const head = ['lib', 'write', 'writes ms', 'render() ms', 'idle render() ms', 'heap B/object'];
console.log(`\nwrite path (node ${process.version}, ${N} ${CLASS}s, ${FRAMES} frames, medians)\n\n${[line(head), line(head.map(() => '---')), ...rows.map(line)].join('\n')}`);
