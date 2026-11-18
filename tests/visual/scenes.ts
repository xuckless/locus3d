// The scene table (browser-safe, no node imports): every visual scene, its module, renderer, viewport, tolerance and page isolation.
import type { RendererKind } from './scene.ts';

/** locus3d run modes (js/src/runtime/modes.ts), restated as a type so this table stays free of package imports. */
export type LocusMode = 'worker-shared' | 'main-single';

/** Whether locus3d is expected to match Three.js on a scene today: `pending` = locus3d does not support this scene yet. */
export type Expectation = 'pass' | 'pending';

/** Whether the page is served cross-origin isolated (COOP/COEP). Decides which harness server loads it. */
export type Isolation = 'isolated' | 'none';

export interface SceneEntry {
  name: string;
  /** Module path relative to this file; its default export is a SceneFn (see scene.ts). */
  module: string;
  /** Renderer family: picks the library entry the scene is given (`three` vs `three/webgpu`, `locus3d` vs `locus3d/webgpu`). */
  renderer: RendererKind;
  viewport: { width: number; height: number };
  tolerance: { pixelThreshold: number; maxDiffRatio: number };
  isolation: Isolation;
  /** Run mode every locus3d renderer in the scene must end up in; the page fails otherwise. Omit when not applicable. */
  locusMode?: LocusMode;
  /** `pass`: failing is a failure. `pending`: locus3d lacks the features; failing is reported as PENDING, passing means flip this to `pass`. */
  expected: Expectation;
}

/** Viewport and tolerance used when a scene does not override them. */
export const DEFAULTS = {
  viewport: { width: 400, height: 300 },
  /** pixelmatch per-pixel colour distance threshold, 0..1. */
  pixelThreshold: 0.1,
  /** Fraction of pixels allowed to differ before the scene fails. */
  maxDiffRatio: 0.001,
};

const tolerance = { pixelThreshold: DEFAULTS.pixelThreshold, maxDiffRatio: DEFAULTS.maxDiffRatio };

/**
 * Renderer-core scenes (MeshBasicMaterial, no textures), each run with both facades: `<name>` is WebGLRenderer
 * (`three` vs `locus3d`), `<name>-webgpu` is WebGPURenderer, both in worker mode (isolated page); scenes marked
 * `fallback` also run as `<name>-fallback` (WebGPURenderer, main-thread mode). Tolerances are the defaults unless a
 * reason is given: the engine reproduces each facade's arithmetic (WebGL: sRGB in the shader, 8-bit blending;
 * WebGPU: linear RGBA16F target and an output pass), so only rounding differences in the last bit are expected,
 * which the per-pixel threshold 0.1 absorbs.
 */
const CORE: readonly { name: string; fallback?: boolean; tolerance?: { pixelThreshold: number; maxDiffRatio: number } }[] = [
  { name: 'perspective-depth', fallback: true },
  { name: 'ortho-zoom-offset' },
  { name: 'transparent-sort', fallback: true },
  { name: 'blending' },
  { name: 'sides' },
  { name: 'alpha-test' },
  { name: 'vertex-colors', fallback: true },
  { name: 'fog' },
  { name: 'fog-exp2' },
  { name: 'multi-material', fallback: true },
  { name: 'layers' },
  { name: 'render-order' },
  { name: 'frustum-culling' },
  { name: 'scissor-viewport', fallback: true },
  { name: 'background-color' },
  { name: 'msaa' },
  { name: 'msaa-off' },
  { name: 'swap', fallback: true },
  { name: 'material-state' },
];

const CORE_SCENES: SceneEntry[] = CORE.flatMap(({ name, fallback, tolerance: t = tolerance }) => {
  const module = `./scenes/${name}.ts`;
  const base = { module, viewport: DEFAULTS.viewport, tolerance: t, expected: 'pass' as const };
  const out: SceneEntry[] = [
    { ...base, name, renderer: 'webgl', isolation: 'isolated', locusMode: 'worker-shared' },
    { ...base, name: `${name}-webgpu`, renderer: 'webgpu', isolation: 'isolated', locusMode: 'worker-shared' },
  ];
  if (fallback) out.push({ ...base, name: `${name}-fallback`, renderer: 'webgpu', isolation: 'none', locusMode: 'main-single' });
  return out;
});

export const SCENES: readonly SceneEntry[] = [
  { name: 'cube-standard', module: './scenes/cube-standard.ts', renderer: 'webgl', viewport: DEFAULTS.viewport, tolerance, isolation: 'none', expected: 'pending' },
  { name: 'cube-standard-webgpu', module: './scenes/cube-standard-webgpu.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'none', expected: 'pending' },
  { name: 'triangle-basic', module: './scenes/triangle-basic.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'isolated', locusMode: 'worker-shared', expected: 'pass' },
  { name: 'triangle-basic-fallback', module: './scenes/triangle-basic.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'none', locusMode: 'main-single', expected: 'pass' },
  { name: 'geometry-indexed', module: './scenes/geometry-indexed.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'isolated', locusMode: 'worker-shared', expected: 'pass' },
  { name: 'geometry-indexed-fallback', module: './scenes/geometry-indexed.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'none', locusMode: 'main-single', expected: 'pass' },
  { name: 'geometry-draw-range', module: './scenes/geometry-draw-range.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'isolated', locusMode: 'worker-shared', expected: 'pass' },
  { name: 'geometry-draw-range-fallback', module: './scenes/geometry-draw-range.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'none', locusMode: 'main-single', expected: 'pass' },
  { name: 'geometry-needs-update', module: './scenes/geometry-needs-update.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'isolated', locusMode: 'worker-shared', expected: 'pass' },
  { name: 'geometry-needs-update-fallback', module: './scenes/geometry-needs-update.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'none', locusMode: 'main-single', expected: 'pass' },
  { name: 'geometry-interleaved', module: './scenes/geometry-interleaved.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'isolated', locusMode: 'worker-shared', expected: 'pass' },
  { name: 'geometry-interleaved-fallback', module: './scenes/geometry-interleaved.ts', renderer: 'webgpu', viewport: DEFAULTS.viewport, tolerance, isolation: 'none', locusMode: 'main-single', expected: 'pass' },
  ...CORE_SCENES,
];
