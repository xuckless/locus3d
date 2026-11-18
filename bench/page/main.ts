// S4 benchmark page: builds N meshes with the library named by ?lib=, then every frame writes every mesh position
// (?write=) and calls renderer.render(), timing the main thread; then times render() alone in frames without writes.
// Ordinary three-shaped code for every library.
import { LIBS, type BenchState, type CaseResult, type LibName, type Stats, type WriteName } from '../cases.ts';

declare global {
  /** `__keep` holds the scene and renderer after the run so memory is measured with them alive. */
  interface Window { __bench: BenchState; __keep: unknown; __continue?: () => void }
}

interface Position { x: number; set(x: number, y: number, z: number): unknown }
interface ObjectLike { position: Position; add(o: ObjectLike): unknown }
/** The part of a three-shaped namespace the benchmark uses (three, three/webgpu and locus3d/webgpu all fit). */
interface Namespace {
  Scene: new () => ObjectLike;
  OrthographicCamera: new (l: number, r: number, t: number, b: number, n: number, f: number) => ObjectLike;
  BufferGeometry: new () => { setAttribute(name: string, a: unknown): unknown };
  BufferAttribute: new (a: Float32Array, itemSize: number) => unknown;
  MeshBasicMaterial: new (p: { color: number }) => unknown;
  Mesh: new (g: unknown, m: unknown) => ObjectLike;
}
interface RendererLike {
  init?(): Promise<unknown>;
  setPixelRatio(r: number): void;
  setSize(w: number, h: number, updateStyle?: boolean): void;
  setClearColor(c: number, a: number): void;
  render(scene: ObjectLike, camera: ObjectLike): void;
}
/** locus3d internals read for engine-side numbers (js/src/runtime/runtime.ts). */
interface LocusRuntime {
  presented(): Promise<void>;
  engineStats(): { frames: number; applyMs: number; renderMs: number };
  records: { u8: Uint8Array };
}

const load = async (lib: LibName, canvas: HTMLCanvasElement): Promise<{ THREE: Namespace; renderer: RendererLike; runtime: () => LocusRuntime | null }> => {
  const row = LIBS[lib];
  if (row.family === 'locus3d') {
    const L = await import('../../js/src/webgpu.ts');
    const renderer = new L.WebGPURenderer({ canvas, locusMode: row.locusMode });
    return { THREE: L as unknown as Namespace, renderer: renderer as unknown as RendererLike, runtime: () => renderer._runtime as unknown as LocusRuntime };
  }
  if (row.family === 'three-webgpu') {
    const T = await import('three/webgpu');
    return { THREE: T as unknown as Namespace, renderer: new T.WebGPURenderer({ canvas, antialias: false }) as unknown as RendererLike, runtime: () => null };
  }
  const T = await import('three');
  return { THREE: T as unknown as Namespace, renderer: new T.WebGLRenderer({ canvas, antialias: false }) as unknown as RendererLike, runtime: () => null };
};

const stats = (xs: readonly number[]): Stats => {
  const s = [...xs].sort((a, b) => a - b);
  const at = (q: number) => s[Math.min(s.length - 1, Math.floor(q * s.length))] ?? NaN;
  return { median: at(0.5), p95: at(0.95), mean: s.reduce((a, b) => a + b, 0) / Math.max(1, s.length) };
};

const nextFrame = () => new Promise<number>((resolve) => requestAnimationFrame(resolve));

/** Per-frame writes, one function per pattern so each loop stays monomorphic. */
const WRITERS: Record<WriteName, (meshes: readonly ObjectLike[], bx: Float64Array, by: Float64Array, phase: number) => void> = {
  x: (meshes, bx, _by, phase) => {
    for (let i = 0; i < meshes.length; i++) meshes[i]!.position.x = bx[i]! + phase;
  },
  set: (meshes, bx, by, phase) => {
    for (let i = 0; i < meshes.length; i++) meshes[i]!.position.set(bx[i]! + phase, by[i]!, 0);
  },
  add: (meshes, _bx, _by, phase) => {
    const d = phase > 0.005 ? -1e-4 : 1e-4;
    for (let i = 0; i < meshes.length; i++) meshes[i]!.position.x += d;
  },
};

const run = async (params: URLSearchParams): Promise<CaseResult> => {
  const lib = params.get('lib') as LibName;
  const write = params.get('write') as WriteName;
  if (!(lib in LIBS)) throw new Error(`unknown lib "${lib}"`);
  if (!(write in WRITERS)) throw new Error(`unknown write "${write}"`);
  const n = Number(params.get('objects'));
  const frames = Number(params.get('frames'));
  const warmup = Number(params.get('warmup'));
  const idle = Number(params.get('idle'));
  const size = Number(params.get('size'));

  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  document.body.append(canvas);
  const { THREE, renderer, runtime } = await load(lib, canvas);
  await renderer.init?.();
  renderer.setPixelRatio(1);
  renderer.setSize(size, size, false);
  renderer.setClearColor(0x101010, 1);
  // The runner reads the JS heap here (renderer ready, no objects) for the per-object heap.
  await new Promise<void>((resolve) => {
    window.__continue = () => {
      window.__bench = { kind: 'running' };
      resolve();
    };
    window.__bench = { kind: 'measure-heap' };
  });

  const t0 = performance.now();
  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  camera.position.set(0, 0, 5);
  const geometry = new THREE.BufferGeometry();
  const s = 0.004;
  geometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array([0, s, 0, -s, -s, 0, s, -s, 0]), 3));
  const material = new THREE.MeshBasicMaterial({ color: 0xff8000 });
  const side = Math.ceil(Math.sqrt(n));
  const bx = new Float64Array(n);
  const by = new Float64Array(n);
  const meshes: ObjectLike[] = [];
  for (let i = 0; i < n; i++) {
    bx[i] = -0.98 + (1.96 * (i % side)) / side;
    by[i] = -0.98 + (1.96 * Math.floor(i / side)) / side;
    const mesh = new THREE.Mesh(geometry, material);
    mesh.position.set(bx[i]!, by[i]!, 0);
    scene.add(mesh);
    meshes.push(mesh);
  }
  const setupMs = performance.now() - t0;
  const t1 = performance.now();
  renderer.render(scene, camera);
  const firstRenderMs = performance.now() - t1;

  const writeMs: number[] = [];
  const renderMs: number[] = [];
  const totalMs: number[] = [];
  const intervalMs: number[] = [];
  const engineApply: number[] = [];
  const engineRender: number[] = [];
  const writer = WRITERS[write];
  let lastStamp = await nextFrame();
  let engineFrames0 = 0;
  let seenEngineFrames = 0;
  for (let f = 0; f < warmup + frames; f++) {
    const stamp = await nextFrame();
    const phase = (f % 100) * 1e-4;
    const rt = runtime();
    if (f === warmup && rt) seenEngineFrames = engineFrames0 = rt.engineStats().frames;
    const a = performance.now();
    writer(meshes, bx, by, phase);
    const b = performance.now();
    renderer.render(scene, camera);
    const c = performance.now();
    if (f < warmup) { lastStamp = stamp; continue; }
    writeMs.push(b - a);
    renderMs.push(c - b);
    totalMs.push(c - a);
    intervalMs.push(stamp - lastStamp);
    lastStamp = stamp;
    if (rt) {
      const e = rt.engineStats();
      if (e.frames !== seenEngineFrames) { engineApply.push(e.applyMs); engineRender.push(e.renderMs); seenEngineFrames = e.frames; }
    }
  }
  const idleRenderMs: number[] = [];
  for (let f = 0; f < idle; f++) {
    await nextFrame();
    const b = performance.now();
    renderer.render(scene, camera);
    idleRenderMs.push(performance.now() - b);
  }
  const rt = runtime();
  if (rt) await rt.presented();
  window.__keep = { scene, camera, renderer, meshes };
  return {
    lib, write, objects: n, frames, setupMs, firstRenderMs,
    writeMs: stats(writeMs), renderMs: stats(renderMs), totalMs: stats(totalMs), idleRenderMs: stats(idleRenderMs), intervalMs: stats(intervalMs),
    engine: rt ? { applyMs: stats(engineApply), renderMs: stats(engineRender), framesRendered: rt.engineStats().frames - engineFrames0, commits: frames } : null,
    wasmMemoryBytes: rt ? rt.records.u8.buffer.byteLength : null,
  };
};

window.__bench = { kind: 'running' };
const params = new URLSearchParams(location.search);
if (params.get('lib') === 'none') window.__bench = { kind: 'baseline' };
else {
  try {
    window.__bench = { kind: 'done', result: await run(params) };
  } catch (e) {
    window.__bench = { kind: 'failed', message: e instanceof Error ? (e.stack ?? e.message) : String(e) };
  }
}
