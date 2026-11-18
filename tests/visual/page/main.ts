// Harness page: loads ?lib=three|locus3d and ?scene=<name>, runs the scene, reports a single state on window.
import { SCENES } from '../scenes.ts';
import type { SceneFn } from '../scene.ts';

/** Explicit page state, read by run.ts via window.__harness. */
export type HarnessState = { kind: 'pending' } | { kind: 'ready' } | { kind: 'failed'; message: string };

declare global {
  interface Window { __harness: HarnessState }
}

const sceneModules = import.meta.glob<{ default: SceneFn }>('../scenes/*.ts');
/** Library entry per renderer family and lib; the scene table's `renderer` field selects the row. */
const libs = {
  webgl: { three: () => import('three'), locus3d: () => import('locus3d') },
  webgpu: { three: () => import('three/webgpu'), locus3d: () => import('locus3d/webgpu') },
} as const;

type LibName = keyof (typeof libs)['webgl'];

/** What the page needs from a locus3d renderer: the internal runtime handle (js/src/renderers/WebGPURenderer.ts). */
interface LocusRenderer { init(): Promise<unknown>; _runtime: { mode: string; presented(): Promise<void> } | null }

/** Renderer classes a scene may create. */
const RENDERER_CLASSES = ['WebGPURenderer', 'WebGLRenderer'] as const;

/**
 * Wraps the namespace's renderer classes so the page sees every renderer the scene creates; the scene stays ordinary
 * three code. locus3d renders asynchronously (possibly in a worker), so the page must await its frames explicitly.
 */
const captureRenderers = (lib: Record<string, unknown>, renderers: unknown[]): Record<string, unknown> => {
  const out = { ...lib };
  for (const name of RENDERER_CLASSES) {
    const Base = lib[name] as (new (...args: unknown[]) => object) | undefined;
    if (Base) out[name] = class extends Base { constructor(...args: unknown[]) { super(...args); renderers.push(this); } };
  }
  return out;
};

/** For locus3d: every renderer ran in the scene's declared mode, and its last commit has been processed by the engine. */
const settleLocus = async (renderers: unknown[], expectedMode: string | undefined): Promise<void> => {
  for (const r of renderers as LocusRenderer[]) {
    await r.init(); // a WebGLRenderer scene never awaits it
    const rt = r._runtime;
    if (!rt) throw new Error('locus3d renderer was never initialized');
    if (expectedMode !== undefined && rt.mode !== expectedMode) throw new Error(`locus3d ran in mode "${rt.mode}", scene expects "${expectedMode}"`);
    await rt.presented();
  }
};

/** Resolves once two animation frames have run after the scene drew, i.e. the frame has gone to the compositor. */
const framePresented = (): Promise<void> =>
  new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));

const run = async (): Promise<HarnessState> => {
  const params = new URLSearchParams(location.search);
  const libName = params.get('lib') as LibName | null;
  const entry = SCENES.find((s) => s.name === params.get('scene'));
  if (!libName || !(libName in libs.webgl)) return { kind: 'failed', message: `unknown lib "${libName}"` };
  if (!entry) return { kind: 'failed', message: `unknown scene "${params.get('scene')}"` };
  const load = sceneModules[entry.module.replace('./', '../')];
  if (!load) return { kind: 'failed', message: `scene module not found: ${entry.module}` };

  if (self.crossOriginIsolated !== (entry.isolation === 'isolated')) {
    return { kind: 'failed', message: `page crossOriginIsolated=${self.crossOriginIsolated}, scene declares isolation "${entry.isolation}"` };
  }

  const canvas = document.createElement('canvas');
  canvas.width = entry.viewport.width;
  canvas.height = entry.viewport.height;
  document.body.append(canvas);
  try {
    const [lib, mod] = await Promise.all([libs[entry.renderer][libName](), load()]);
    const renderers: unknown[] = [];
    await mod.default(captureRenderers(lib as Record<string, unknown>, renderers) as never, canvas);
    if (libName === 'locus3d') await settleLocus(renderers, entry.locusMode);
    await framePresented();
    return { kind: 'ready' };
  } catch (e) {
    return { kind: 'failed', message: e instanceof Error ? e.message : String(e) };
  }
};

window.__harness = { kind: 'pending' };
window.__harness = await run();
