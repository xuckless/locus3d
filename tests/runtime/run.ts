// Runtime test runner (S6 tearing test with negative controls, engine boot and error propagation): serves
// tests/runtime/page, runs every row of RUNS in headless Chromium, exits 1 on any failure.
// Usage: pnpm test:runtime [--ms=4000] [name ...]
import { join } from 'node:path';
import { chromium, type Browser } from '@playwright/test';
import { createServer, type ViteDevServer } from 'vite';
import { CHROMIUM_PROFILES, DEFAULT_PROFILE, type ChromiumProfile } from '../visual/config.ts';
import type { BootFailure, BootResult } from './page/boot.ts';
import type { FrameCommitResult } from './page/frame-commit.ts';
import type { GeometryResult } from './page/geometry.ts';
import type { RendererResult } from './page/renderer.ts';
import type { MemoryResult } from './page/memory.ts';
import type { SceneGraphResult } from './page/scene-graph.ts';
import type { PageResult, TestName } from './page/main.ts';
import { bootFailureProblems, bootProblems, problems, protocolProblems, tearingControlProblems } from './verdicts.ts';

const msArg = process.argv.find((a) => a.startsWith('--ms='));
const DURATION_MS = msArg ? Number(msArg.slice(5)) : 4000;

type Isolation = 'isolated' | 'none';
/**
 * `webgpu`: the shared Chromium profile. `webgpu-gc`: the same with gc() exposed. `no-webgpu`: plain headless launch,
 * where WebGPU is unavailable.
 */
type BrowserKind = 'webgpu' | 'webgpu-gc' | 'no-webgpu';

interface Run {
  name: string;
  test: TestName;
  params: Record<string, string>;
  isolation: Isolation;
  browser: BrowserKind;
  /** Problems found in the page's value (empty = pass). */
  check(value: unknown): string[];
}

const tearingControl = (v: unknown) => tearingControlProblems(v as FrameCommitResult);

const bootChecks = (mode: string) => (v: unknown) => bootProblems(mode, v as BootResult);

const RUNS: readonly Run[] = [
  {
    name: 'frame-commit:protocol', test: 'frame-commit', params: { mode: 'protocol' }, isolation: 'isolated', browser: 'webgpu',
    check: (v) => protocolProblems(v as FrameCommitResult),
  },
  { name: 'frame-commit:live (negative control)', test: 'frame-commit', params: { mode: 'live' }, isolation: 'isolated', browser: 'webgpu', check: tearingControl },
  { name: 'frame-commit:bypass (negative control)', test: 'frame-commit', params: { mode: 'bypass' }, isolation: 'isolated', browser: 'webgpu', check: tearingControl },
  { name: 'boot:worker-shared', test: 'boot', params: { mode: 'worker-shared' }, isolation: 'isolated', browser: 'webgpu', check: bootChecks('worker-shared') },
  { name: 'boot:main-single', test: 'boot', params: { mode: 'main-single' }, isolation: 'none', browser: 'webgpu', check: bootChecks('main-single') },
  ...(['worker-shared', 'main-single'] as const).map((mode): Run => ({
    name: `scene-graph:${mode}`, test: 'scene-graph', params: { mode, seeds: '24', steps: '400' }, isolation: mode === 'worker-shared' ? 'isolated' : 'none', browser: 'webgpu',
    check: (v) => {
      const r = v as SceneGraphResult;
      return problems([
        [r.mode !== mode, `ran in mode ${r.mode}`],
        [r.mismatch !== null, `main-thread mismatch with three: ${JSON.stringify(r.mismatch)}`],
        [r.engineMismatch !== null, `engine mismatch: ${r.engineMismatch}`],
        [r.engineChecks < 1000, `only ${r.engineChecks} engine world matrices checked`],
      ]);
    },
  })),
  ...(['worker-shared', 'main-single'] as const).map((mode): Run => ({
    name: `memory:${mode}`, test: 'memory', params: { mode }, isolation: mode === 'worker-shared' ? 'isolated' : 'none', browser: 'webgpu-gc',
    check: (v) => {
      const r = v as MemoryResult;
      return problems([
        [r.small.objectChunks > 2, `a ${r.small.objects}-object scene uses ${r.small.objectChunks} object chunks`],
        [r.small.memoryMB > 32, `a ${r.small.objects}-object scene uses ${r.small.memoryMB.toFixed(1)} MB of engine memory`],
        [r.churn.peakChunks > 16, `1M create/remove churn grew to ${r.churn.peakChunks} object chunks`],
        [r.churn.memoryMB > 128, `1M create/remove churn grew engine memory to ${r.churn.memoryMB.toFixed(1)} MB`],
        // One round alive at a time: 2 materials, 1 geometry, 4 List entries (2 groups + 2 array elements) per mesh.
        [r.records.after.materials !== r.records.before.materials, `${r.records.after.materials} material records in use after churn, ${r.records.before.materials} before (not freed)`],
        [r.records.after.geometries !== r.records.before.geometries, `${r.records.after.geometries} geometry records in use after churn, ${r.records.before.geometries} before (not freed)`],
        [r.records.materialHighWater > 4 * 2 * r.records.perRound, `material slot high-water ${r.records.materialHighWater} for ${2 * r.records.perRound} live materials (slots not recycled)`],
        [r.records.geometryHighWater > 4 * r.records.perRound, `geometry slot high-water ${r.records.geometryHighWater} for ${r.records.perRound} live geometries (slots not recycled)`],
        [r.records.listHighWater > 4 * 4 * r.records.perRound, `List slot high-water ${r.records.listHighWater} for ${4 * r.records.perRound} live entries (material-array Lists leak)`],
        [r.records.memoryMB > r.records.beforeMemoryMB + 16, `record churn grew engine memory from ${r.records.beforeMemoryMB.toFixed(1)} to ${r.records.memoryMB.toFixed(1)} MB`],
      ]);
    },
  })),
  ...(['worker-shared', 'main-single'] as const).map((mode): Run => ({
    name: `geometry:${mode}`, test: 'geometry', params: { mode }, isolation: mode === 'worker-shared' ? 'isolated' : 'none', browser: 'webgpu-gc',
    check: (v) => {
      const r = v as GeometryResult;
      const live = r.churn.perRound * 2; // position + index per geometry, one round alive at a time
      return problems([
        [r.mode !== mode, `ran in mode ${r.mode}`],
        [r.churn.peakGpuBuffers < r.baseline.gpuBuffers + live, `only ${r.churn.peakGpuBuffers} GPU buffers while ${live} attributes were drawn (uploads did not happen)`],
        [r.churn.finalGpuBuffers !== r.baseline.gpuBuffers, `${r.churn.finalGpuBuffers} GPU buffers after churn, ${r.baseline.gpuBuffers} before (not released)`],
        [r.churn.attributeHighWater > 4 * live, `attribute slot high-water ${r.churn.attributeHighWater} for ${live} live attributes (slots not recycled)`],
        [r.churn.pending.releases + r.churn.pending.sources + r.churn.pending.geometries !== 0, `work still queued after churn: ${JSON.stringify(r.churn.pending)}`],
        [r.churn.memoryMB > r.baseline.memoryMB + 64, `churn grew engine memory from ${r.baseline.memoryMB.toFixed(1)} to ${r.churn.memoryMB.toFixed(1)} MB`],
        [r.upload.memoryMB > r.churn.memoryMB + 2 * 32 + 8, `a ${r.upload.bytes / (1 << 20)} MB upload grew engine memory to ${r.upload.memoryMB.toFixed(1)} MB`],
      ]);
    },
  })),
  ...(['worker-shared', 'main-single'] as const).map((mode): Run => ({
    name: `renderer:${mode}`, test: 'renderer', params: { mode }, isolation: mode === 'worker-shared' ? 'isolated' : 'none', browser: 'webgpu',
    check: (v) => {
      const r = v as RendererResult;
      return problems([
        [r.mode !== mode, `ran in mode ${r.mode}`],
        ...r.cases.flatMap((c): [boolean, string][] => [
          [c.locus.calls !== c.three.calls, `${c.name}: info.render.calls ${c.locus.calls}, three ${c.three.calls}`],
          [c.locus.triangles !== c.three.triangles, `${c.name}: info.render.triangles ${c.locus.triangles}, three ${c.three.triangles}`],
          [c.locus.callbacks.join('|') !== c.three.callbacks.join('|'), `${c.name}: render callbacks ${JSON.stringify(c.locus.callbacks)}, three ${JSON.stringify(c.three.callbacks)}`],
        ]),
        [r.state.canvasWidth !== 150 || r.state.canvasHeight !== 60, `canvas ${r.state.canvasWidth}x${r.state.canvasHeight} after setSize(100, 40) at ratio 1.5`],
        [r.state.drawingBuffer.join() !== '150,60', `drawing buffer ${r.state.drawingBuffer}`],
        [!r.state.heldRenderDrawn, `render() before init was not drawn once ready (calls ${r.state.heldCalls})`],
        [r.state.throws.some((m) => !/not supported yet \(TODO Phase/.test(m)), `not-supported members: ${JSON.stringify(r.state.throws)}`],
      ]);
    },
  })),
  ...(['worker-shared', 'main-single'] as const).map((mode): Run => ({
    name: `boot-failure:${mode} (no WebGPU)`, test: 'boot', params: { mode, expect: 'failure' }, isolation: mode === 'worker-shared' ? 'isolated' : 'none', browser: 'no-webgpu',
    check: (v) => bootFailureProblems(v as BootFailure),
  })),
];

const HEADERS: Record<Isolation, Record<string, string>> = {
  isolated: { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' },
  none: {},
};

const profile = (process.env.LOCUS_CHROMIUM_PROFILE ?? DEFAULT_PROFILE) as ChromiumProfile;
const BROWSER_ARGS: Record<BrowserKind, readonly string[]> = {
  webgpu: CHROMIUM_PROFILES[profile],
  'webgpu-gc': [...CHROMIUM_PROFILES[profile], '--js-flags=--expose-gc'],
  'no-webgpu': [],
};

const startServer = async (isolation: Isolation) => {
  const server = await createServer({
    configFile: false,
    root: join(import.meta.dirname, 'page'),
    server: { port: 0, fs: { strict: false }, headers: HEADERS[isolation] },
    logLevel: 'warn',
  });
  await server.listen();
  const url = server.resolvedUrls?.local[0]?.replace(/\/$/, '');
  if (!url) throw new Error('vite did not report a local URL');
  return { server, url };
};

const only = process.argv.slice(2).filter((a) => !a.startsWith('--'));
const selected = only.length === 0 ? RUNS : RUNS.filter((r) => only.some((o) => r.name.startsWith(o)));
const servers = new Map<Isolation, { server: ViteDevServer; url: string }>();
const browsers = new Map<BrowserKind, Browser>();
let failed = 0;
try {
  for (const run of selected) {
    if (!servers.has(run.isolation)) servers.set(run.isolation, await startServer(run.isolation));
    if (!browsers.has(run.browser)) browsers.set(run.browser, await chromium.launch({ args: [...BROWSER_ARGS[run.browser]] }));
    const page = await browsers.get(run.browser)!.newPage();
    const pageErrors: string[] = [];
    page.on('pageerror', (e) => pageErrors.push(e.message));
    const query = new URLSearchParams({ test: run.test, ms: String(DURATION_MS), ...run.params });
    await page.goto(`${servers.get(run.isolation)!.url}/?${query}`);
    await page.waitForFunction(() => (window as unknown as { __result?: PageResult }).__result?.state !== 'running', null, { timeout: DURATION_MS + 60_000 });
    const result = await page.evaluate(() => (window as unknown as { __result: PageResult }).__result);
    await page.close();
    const found = result.state === 'done' ? run.check(result.value) : [result.state === 'failed' ? result.message : 'page did not finish'];
    found.push(...pageErrors.map((e) => `page error: ${e}`));
    if (found.length > 0) failed++;
    console.log(`[${found.length === 0 ? 'PASS' : 'FAIL'}] ${run.name} ${result.state === 'done' ? JSON.stringify(result.value) : ''}`);
    for (const p of found) console.log(`    ${p}`);
  }
} finally {
  for (const b of browsers.values()) await b.close();
  for (const s of servers.values()) await s.server.close();
}
process.exit(failed === 0 ? 0 : 1);
