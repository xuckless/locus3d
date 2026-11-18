// The declared check table: every page the runner loads, how it is served and how its result is read. Pure data (no node imports): the Mac collector reads it too.
import { SCENES } from '../visual/scenes.ts';
import type { Isolation } from './serve.ts';

export interface CheckSpec {
  id: string;
  title: string;
  /** Site-relative page URL (path and query). */
  page: string;
  isolation: Isolation;
  /** JS expression, true once the page has published its result. */
  doneExpr: string;
  /** JS function body returning the (JSON-serialisable) result. */
  readExpr: string;
  /** Element screenshot taken after `doneExpr` plus a settle delay (WebDriver element screenshot, see README). */
  screenshot?: { selector: string; settleMs: number };
  viewport?: { width: number; height: number };
  timeoutMs: number;
}

const RESULT_DONE = "window.__result !== undefined && window.__result.state !== 'running'";
const RESULT_READ = 'return window.__result;';

const probe = (id: string, isolation: Isolation): CheckSpec => ({
  id, title: `capability probe (${isolation === 'isolated' ? 'COOP/COEP' : 'no isolation headers'})`, page: '/tests/crossbrowser/pages/probe.html', isolation, doneExpr: RESULT_DONE, readExpr: RESULT_READ, timeoutMs: 30_000,
});

/** One S2/S3/S5 spike scenario; `wasm` is the spike build variant. */
const s2 = (scenario: string, wasm: 'debug' | 'speed', timeoutMs: number): CheckSpec => ({
  id: `s2:${scenario}:${wasm}`, title: `spike S2/S3/S5 scenario ${scenario} (${wasm})`, page: `/spikes/s2-shared-memory/index.html?scenario=${scenario}&wasm=${wasm}`,
  isolation: 'isolated', doneExpr: RESULT_DONE, readExpr: RESULT_READ, timeoutMs,
});

const BUILT = '/tests/crossbrowser/out/built';

/** Duration of the S6 frame-commit tearing run; the full harness default is 4000 ms. */
const FRAME_COMMIT_MS = 3000;

/** One `tests/runtime/` browser test page (built by build-pages.ts). */
const runtime = (test: string, mode: string, isolation: Isolation): CheckSpec => ({
  id: `rt:${test}:${mode}`, title: `runtime test ${test} (${mode})`, page: `${BUILT}/runtime/index.html?test=${test === 'boot-failure' ? 'boot&expect=failure' : test}&mode=${mode}&ms=${FRAME_COMMIT_MS}`,
  isolation, doneExpr: RESULT_DONE, readExpr: RESULT_READ, timeoutMs: FRAME_COMMIT_MS + 60_000,
});

/** Phase 0 exit scenes of the visual harness, rendered by locus3d and by three.js (the same-browser reference). */
const VISUAL_SCENES = ['triangle-basic', 'triangle-basic-fallback'] as const;

const visual = (scene: (typeof VISUAL_SCENES)[number], lib: 'three' | 'locus3d'): CheckSpec => {
  const entry = SCENES.find((s) => s.name === scene)!;
  return {
    id: `visual:${scene}:${lib}`, title: `visual scene ${scene} rendered by ${lib}`, page: `${BUILT}/visual/index.html?scene=${scene}&lib=${lib}`, isolation: entry.isolation,
    doneExpr: "window.__harness !== undefined && window.__harness.kind !== 'pending'", readExpr: 'return window.__harness;',
    screenshot: { selector: 'canvas', settleMs: 300 }, viewport: { width: 1400, height: 1000 }, timeoutMs: 60_000,
  };
};

export const CHECKS: readonly CheckSpec[] = [
  probe('probe:isolated', 'isolated'),
  probe('probe:plain', 'none'),
  {
    id: 's1', title: 'spike S1: Odin + WebGPU triangle in a Worker', page: '/spikes/s1-wgpu-worker/index.html', isolation: 'none',
    doneExpr: 'document.body.dataset.worker !== undefined', readExpr: 'return document.body.dataset.worker;',
    screenshot: { selector: '#canvas', settleMs: 1000 }, viewport: { width: 400, height: 400 }, timeoutMs: 30_000,
  },
  s2('s2s3', 'debug', 90_000), s2('s2s3', 'speed', 90_000),
  s2('oob', 'debug', 90_000), s2('oob', 'speed', 90_000),
  s2('s5', 'speed', 120_000),
  s2('alloc', 'debug', 40_000), s2('alloc', 'speed', 40_000),
  s2('sharedstack', 'debug', 40_000), s2('sharedstack', 'speed', 40_000),
  runtime('boot', 'worker-shared', 'isolated'),
  runtime('boot', 'main-single', 'none'),
  runtime('boot-failure', 'worker-shared', 'isolated'),
  runtime('boot-failure', 'main-single', 'none'),
  runtime('frame-commit', 'protocol', 'isolated'),
  runtime('frame-commit', 'live', 'isolated'),
  runtime('frame-commit', 'bypass', 'isolated'),
  ...VISUAL_SCENES.flatMap((scene) => [visual(scene, 'three'), visual(scene, 'locus3d')]),
];
