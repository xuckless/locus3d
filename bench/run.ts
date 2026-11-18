// S4 benchmark runner: serves bench/page cross-origin isolated, runs every (lib, write) case in a fresh headless
// Chromium on the real GPU (`gpu` profile; main-thread numbers are the point, swiftshader GPU timings are meaningless),
// prints a table and writes bench/results/s4-<label>-<time>.{json,md}.
// Usage: pnpm bench [--objects=100000] [--frames=60] [--warmup=15] [--idle=30] [--libs=a,b] [--writes=x,set] [--label=name]
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { chromium, type Page } from '@playwright/test';
import { createServer } from 'vite';
import { Real } from '../js/src/abi/abi.ts';
import { BUILD_MODE } from '../js/src/runtime/generated/build.js';
import { CHROMIUM_PROFILES } from '../tests/visual/config.ts';
import { DEFAULTS, LIBS, WRITES, type BenchState, type CaseResult, type LibName, type WriteName } from './cases.ts';
import { treePssBytes } from './memory.ts';

const here = import.meta.dirname;
const arg = (name: string) => process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3);
const list = <T extends string>(name: string, all: readonly T[]): T[] => {
  const v = arg(name);
  if (v === undefined) return [...all];
  const picked = v.split(',') as T[];
  for (const p of picked) if (!all.includes(p)) throw new Error(`unknown ${name} "${p}" (known: ${all.join(', ')})`);
  return picked;
};

const params = {
  objects: Number(arg('objects') ?? DEFAULTS.objects),
  frames: Number(arg('frames') ?? DEFAULTS.frames),
  warmup: Number(arg('warmup') ?? DEFAULTS.warmup),
  idle: Number(arg('idle') ?? DEFAULTS.idle),
  size: DEFAULTS.size,
};
const libs = list<LibName>('libs', Object.keys(LIBS) as LibName[]);
const writes = list<WriteName>('writes', Object.keys(WRITES) as WriteName[]);
const label = arg('label') ?? `real-${Real.type}`;
if (BUILD_MODE !== 'release' && !process.argv.includes('--allow-debug')) {
  throw new Error(`engine build is "${BUILD_MODE}"; run tools/build.sh --release first (or pass --allow-debug)`);
}

interface Measured extends CaseResult {
  /** Main-thread JS heap after a forced GC (CDP Runtime.getHeapUsage), and before any object existed. */
  jsHeapBytes: number;
  emptyHeapBytes: number;
  /** PSS of the whole browser process tree after the run, and on the empty baseline page before it. */
  pssBytes: number | null;
  baselinePssBytes: number | null;
}

const ISOLATED = { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' };

const server = await createServer({
  configFile: false,
  root: join(here, 'page'),
  // No HMR and no file watching: an edit elsewhere in the tree must not reload the page mid-run (it then waits forever).
  server: { port: 0, fs: { strict: false }, headers: ISOLATED, hmr: false, watch: null },
  logLevel: 'warn',
});
await server.listen();
const baseUrl = server.resolvedUrls?.local[0]?.replace(/\/$/, '');
if (!baseUrl) throw new Error('vite did not report a local URL');

/** Waits until the page's state is one of `kinds` (or failed). */
const waitForBench = async (page: Page, timeoutMs: number, kinds: readonly BenchState['kind'][] = ['baseline', 'measure-heap', 'done']): Promise<BenchState> => {
  await page.waitForFunction((ks) => {
    const kind = (window as unknown as { __bench?: BenchState }).__bench?.kind;
    return kind === 'failed' || (kind !== undefined && ks.includes(kind));
  }, kinds, { timeout: timeoutMs });
  return page.evaluate(() => (window as unknown as { __bench: BenchState }).__bench);
};

/** Main-thread JS heap after a forced GC. */
const heapAfterGc = async (page: Page): Promise<number> => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('HeapProfiler.collectGarbage');
  const heap = (await cdp.send('Runtime.getHeapUsage')) as { usedSize: number };
  await cdp.detach();
  return heap.usedSize;
};

const settle = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** One case in a fresh browser, so process memory belongs to this case alone. */
const runCase = async (lib: LibName, write: WriteName): Promise<Measured> => {
  const browserServer = await chromium.launchServer({ args: [...CHROMIUM_PROFILES.gpu] });
  const pid = browserServer.process().pid!;
  const browser = await chromium.connect(browserServer.wsEndpoint());
  try {
    const page = await browser.newPage();
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('console', (m) => { if (m.type() === 'error' || m.type() === 'warning') errors.push(`console.${m.type()}: ${m.text()}`); });
    // Hard bound per case (scaled by object count): a page awaiting something that never resolves fails here.
    const budgetMs = LIBS[lib].timeoutMinutes * 60_000 * Math.max(1, params.objects / 100_000) * Math.max(1, params.frames / 60);
    const deadline = Date.now() + budgetMs;
    const left = () => Math.max(1000, deadline - Date.now());
    await page.goto(`${baseUrl}/?lib=none`);
    await waitForBench(page, 30_000);
    await settle(500);
    const baselinePssBytes = treePssBytes(pid);
    const q = new URLSearchParams({
      lib, write, objects: String(params.objects), frames: String(params.frames), warmup: String(params.warmup), idle: String(params.idle), size: String(params.size),
    });
    await page.goto(`${baseUrl}/?${q}`);
    const fail = (state: BenchState) => new Error(`${lib}/${write}: ${state.kind === 'failed' ? state.message : state.kind}; ${errors.join('; ')}`);
    const timedOut = async (phase: string) => {
      const state = await page.evaluate(() => (window as unknown as { __bench?: BenchState }).__bench?.kind ?? 'none').catch(() => 'unreadable');
      return new Error(`${lib}/${write}: no result within ${(budgetMs / 60_000).toFixed(0)} min (${phase}; page state "${state}"); page errors: ${errors.slice(-10).join(' | ') || 'none'}`);
    };
    const ready = await waitForBench(page, left(), ['measure-heap']).catch(async () => { throw await timedOut('waiting for renderer init'); });
    if (ready.kind !== 'measure-heap') throw fail(ready);
    const emptyHeapBytes = await heapAfterGc(page);
    await page.evaluate(() => (window as unknown as { __continue: () => void }).__continue());
    const state = await waitForBench(page, left(), ['done']).catch(async () => { throw await timedOut('running frames'); });
    if (state.kind !== 'done') throw fail(state);
    const jsHeapBytes = await heapAfterGc(page);
    const pssBytes = treePssBytes(pid);
    return { ...state.result, jsHeapBytes, emptyHeapBytes, pssBytes, baselinePssBytes };
  } finally {
    await browser.close();
    await browserServer.close();
  }
};

/** Adapter and browser identity, recorded with the results. */
const environment = async () => {
  const browser = await chromium.launch({ args: [...CHROMIUM_PROFILES.gpu] });
  try {
    const page = await browser.newPage();
    await page.goto(`${baseUrl}/?lib=none`);
    const gpu = await page.evaluate(async () => {
      const adapter = await (navigator as unknown as { gpu?: { requestAdapter(): Promise<{ info?: Record<string, string> } | null> } }).gpu?.requestAdapter();
      const info = adapter?.info;
      return info ? `${info.vendor ?? ''} ${info.architecture ?? ''} ${info.description ?? ''}`.trim() : 'no WebGPU adapter';
    });
    // CPU affinity matters on hybrid CPUs (performance vs efficiency cores roughly halve main-thread numbers).
    const affinity = /Cpus_allowed_list:\s*(\S+)/.exec(readFileSync('/proc/self/status', 'utf8'))?.[1] ?? 'unknown';
    return { chromium: browser.version(), gpu, cpus: `${(await import('node:os')).cpus()[0]?.model ?? 'unknown'} (affinity ${affinity})` };
  } finally {
    await browser.close();
  }
};

const ms = (x: number) => x.toFixed(2);
const mb = (x: number | null) => (x === null ? 'n/a' : (x / 2 ** 20).toFixed(0));

const tableOf = (rows: readonly Measured[]): string => {
  const head = [
    'lib', 'write', 'writes ms', 'render() ms', 'main total ms (p95)', 'idle render() ms', 'rAF ms', 'engine apply+render ms', 'engine frames/commits',
    'first render ms', 'JS heap MB', 'heap B/object', 'PSS MB (+ vs empty)', 'wasm mem MB',
  ];
  const body = rows.map((r) => [
    r.lib, r.write, ms(r.writeMs.median), ms(r.renderMs.median), `${ms(r.totalMs.median)} (${ms(r.totalMs.p95)})`, ms(r.idleRenderMs.median), ms(r.intervalMs.median),
    r.engine ? `${ms(r.engine.applyMs.median)} + ${ms(r.engine.renderMs.median)}` : '-',
    r.engine ? `${r.engine.framesRendered}/${r.engine.commits}` : '-',
    ms(r.firstRenderMs), mb(r.jsHeapBytes), ((r.jsHeapBytes - r.emptyHeapBytes) / r.objects).toFixed(0),
    r.pssBytes === null ? 'n/a' : `${mb(r.pssBytes)} (+${mb(r.pssBytes - (r.baselinePssBytes ?? 0))})`,
    r.wasmMemoryBytes === null ? '-' : mb(r.wasmMemoryBytes),
  ]);
  const line = (cells: readonly string[]) => `| ${cells.join(' | ')} |`;
  return [line(head), line(head.map(() => '---')), ...body.map(line)].join('\n');
};

try {
  const env = await environment();
  console.log(`S4 bench: ${params.objects} objects, ${params.warmup} warm-up + ${params.frames} timed frames, Real = ${Real.type}, engine ${BUILD_MODE}`);
  console.log(`chromium ${env.chromium}, GPU: ${env.gpu}, CPU: ${env.cpus}`);
  const rows: Measured[] = [];
  const failures: string[] = [];
  for (const write of writes) {
    for (const lib of libs) {
      try {
        const r = await runCase(lib, write);
        console.log(`  ${lib} ${write}: total ${ms(r.totalMs.median)} ms (writes ${ms(r.writeMs.median)}, render ${ms(r.renderMs.median)})`);
        rows.push(r);
      } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        console.log(`  ${lib} ${write}: FAILED ${message}`);
        failures.push(message);
      }
    }
  }
  if (failures.length > 0) process.exitCode = 1;
  const table = tableOf(rows);
  console.log(`\n${table}\n`);
  const stamp = new Date().toISOString().replace(/[:.]/g, '-');
  const outDir = join(here, 'results');
  mkdirSync(outDir, { recursive: true });
  const base = join(outDir, `s4-${label}-${stamp}`);
  const meta = { date: new Date().toISOString(), label, real: Real.type, buildMode: BUILD_MODE, ...env, params, writes: WRITES };
  writeFileSync(`${base}.json`, `${JSON.stringify({ ...meta, cases: rows, failures }, null, 2)}\n`);
  writeFileSync(
    `${base}.md`,
    `# S4 ${label}\n\n${meta.date}; ${params.objects} objects; ${params.warmup}+${params.frames} frames (+${params.idle} without writes); Real = ${Real.type}; engine ${BUILD_MODE}; ` +
      `chromium ${env.chromium}; GPU ${env.gpu}; CPU ${env.cpus}. Medians unless noted; ms are main-thread wall time per frame.\n\n${table}\n${failures.map((f) => `\nFAILED: ${f}\n`).join('')}`,
  );
  console.log(`results: ${base}.{json,md}`);
} finally {
  await server.close();
}
