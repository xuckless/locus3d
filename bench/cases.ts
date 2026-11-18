// The S4 benchmark's declarative tables (browser-safe): libraries under test, write patterns, and run parameters.

/** Library under test -> how the page creates its renderer. */
export const LIBS = {
  /** locus3d, engine in a Worker (the default mode on a cross-origin isolated page). */
  'locus3d-worker': { family: 'locus3d', locusMode: 'worker-shared', timeoutMinutes: 5 },
  /** locus3d forced into main-single mode: the engine renders on main inside render(). */
  'locus3d-single': { family: 'locus3d', locusMode: 'main-single', timeoutMinutes: 5 },
  /** three@0.187.0 WebGPURenderer (`three/webgpu`), the API locus3d mirrors (~0.3-0.5 s per frame at 100k). */
  'three-webgpu': { family: 'three-webgpu', timeoutMinutes: 15 },
  /** three@0.187.0 WebGLRenderer, Three's most used renderer. */
  'three-webgl': { family: 'three-webgl', timeoutMinutes: 5 },
} as const;

export type LibName = keyof typeof LIBS;

/** Per-frame write applied to every mesh: base position plus a frame-dependent phase. */
export const WRITES = {
  /** `mesh.position.x = v`: one property store. */
  x: 'position.x = v',
  /** `mesh.position.set(x, y, z)`. */
  set: 'position.set(x, y, z)',
  /** `mesh.position.x += d`: read-modify-write (getter + setter), the usual animation idiom. */
  add: 'position.x += d',
} as const;

export type WriteName = keyof typeof WRITES;

export const DEFAULTS = {
  objects: 100_000,
  /** Frames timed after warm-up. */
  frames: 60,
  /** Frames run first and discarded (JIT, pipeline creation, first uploads). */
  warmup: 15,
  /** Frames timed after the write frames with no writes at all: render() when nothing changed. */
  idle: 30,
  /** Canvas size in CSS pixels (pixel ratio 1). */
  size: 512,
} as const;

/**
 * What the page publishes on window.__bench; `baseline` is the empty page (?lib=none) used for memory baselines;
 * `measure-heap` waits (renderer ready, no objects yet) until the runner has read the JS heap and called __continue().
 */
export type BenchState =
  | { kind: 'running' } | { kind: 'baseline' } | { kind: 'measure-heap' } | { kind: 'done'; result: CaseResult } | { kind: 'failed'; message: string };

export interface Stats {
  median: number;
  p95: number;
  mean: number;
}

export interface CaseResult {
  lib: LibName;
  write: WriteName;
  objects: number;
  frames: number;
  /** Creating the meshes and adding them to the scene (main thread). */
  setupMs: number;
  /** The first render() (for locus3d: attaching every facade to engine memory, plus the first commit). */
  firstRenderMs: number;
  /** Main-thread ms per frame. */
  writeMs: Stats;
  renderMs: Stats;
  totalMs: Stats;
  /** render() in frames without any write (nothing changed since the last frame). */
  idleRenderMs: Stats;
  /** requestAnimationFrame interval (16.7 ms when main keeps up with a 60 Hz display). */
  intervalMs: Stats;
  /** locus3d only: engine-thread CPU ms per rendered frame and how many commits it rendered (merged commits render once). */
  engine: { applyMs: Stats; renderMs: Stats; framesRendered: number; commits: number } | null;
  /** locus3d only: engine linear memory size in bytes. */
  wasmMemoryBytes: number | null;
}
