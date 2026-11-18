// Runs every spike scenario in headless Chromium (real Worker, COOP/COEP), prints what was verified, exits 1 on any failed check.
// Usage: pnpm exec tsx spikes/s2-shared-memory/check.ts [scenario[:wasm] ...]   (run ./build.sh first; no args = all runs)
import { chromium } from '@playwright/test';
import { CHROMIUM_PROFILES, DEFAULT_PROFILE } from '../../tests/visual/config.ts';
import { startServer } from './server.ts';

type Entry = { kind: 'check' | 'info'; name: string; ok: boolean; detail: unknown };
type PageResult = { state: 'done' | 'failed'; scenario: string; variant: string; value?: unknown; error?: string; entries: Entry[] };

/**
 * Every scenario run, in order. `checks`: every check must pass. `hazard`: a negative control whose
 * page returns true (or crashes) when it reproduced the hazard; each hazard scenario must reproduce in
 * at least one of its runs, because whether a given race hits in a given run is timing-dependent.
 */
const ALL_RUNS = [
  { scenario: 's2s3', wasm: 'debug', expect: 'checks' },
  { scenario: 's2s3', wasm: 'speed', expect: 'checks' },
  { scenario: 'alloc', wasm: 'debug', expect: 'hazard' },
  { scenario: 'alloc', wasm: 'speed', expect: 'hazard' },
  { scenario: 'sharedstack', wasm: 'debug', expect: 'hazard' },
  { scenario: 'sharedstack', wasm: 'speed', expect: 'hazard' },
  { scenario: 'oob', wasm: 'debug', expect: 'checks' },
  { scenario: 'oob', wasm: 'speed', expect: 'checks' },
  { scenario: 's5', wasm: 'speed', expect: 'checks' },
] as const;
const filters = process.argv.slice(2);
const RUNS = filters.length === 0 ? ALL_RUNS : ALL_RUNS.filter((r) => filters.some((f) => f === r.scenario || f === `${r.scenario}:${r.wasm}`));

const compact = (v: unknown) => JSON.stringify(v, (_k, x) => (typeof x === 'number' && !Number.isInteger(x) ? +x.toFixed(4) : x));

const ENTRY_PREFIX = '[entry] ';
const BROWSER_CHANNEL = process.env.LOCUS_SPIKE_CHANNEL ?? 'chromium'; // 'chromium-headless-shell' reproduces the OOB crash

/** One fresh browser per run, so a page that hangs inside wasm (an observed outcome) cannot block the rest. */
const runPage = async (baseUrl: string, run: (typeof RUNS)[number]): Promise<{ result: PageResult; pageErrors: string[] }> => {
  // Full Chromium, not Playwright's default chrome-headless-shell: in headless-shell 1255 any wasm
  // out-of-bounds access kills the renderer (SEGV) instead of throwing a RuntimeError (see README).
  // launchServer so a renderer spinning inside wasm can be killed (browser.close() waits on it).
  const browserServer = await chromium.launchServer({ channel: BROWSER_CHANNEL, args: [...CHROMIUM_PROFILES[DEFAULT_PROFILE]] });
  const browser = await chromium.connect(browserServer.wsEndpoint());
  const page = await browser.newPage();
  const pageErrors: string[] = [];
  const streamed: Entry[] = []; // entries also arrive via console, so a hung or crashed page keeps what it logged
  page.on('pageerror', (e) => pageErrors.push(e.message));
  page.on('console', (m) => {
    if (m.text().startsWith(ENTRY_PREFIX)) streamed.push(JSON.parse(m.text().slice(ENTRY_PREFIX.length)));
    else if (m.type() === 'error') pageErrors.push(m.text());
  });
  const deadlineMs = run.expect === 'hazard' ? 30_000 : 90_000;
  const finish = async () => {
    await page.goto(`${baseUrl}/?scenario=${run.scenario}&wasm=${run.wasm}`);
    await page.waitForFunction(() => (window as unknown as { __result?: { state: string } }).__result?.state !== 'running', null, { timeout: deadlineMs });
    return await page.evaluate(() => (window as unknown as { __result: PageResult }).__result);
  };
  // Node-side deadline too: waitForFunction polls inside the renderer, which a wasm livelock never yields.
  const hung = new Promise<never>((_, reject) => setTimeout(() => reject(new Error(`page hung for ${deadlineMs / 1000} s`)), deadlineMs + 5_000));
  try {
    return { result: await Promise.race([finish(), hung]), pageErrors };
  } catch (e) {
    // A crashed or hung page is a result too for the negative controls (both have been observed).
    return { result: { state: 'failed', scenario: run.scenario, variant: run.wasm, error: `page lost: ${String(e).split('\n')[0]}`, entries: streamed }, pageErrors };
  } finally {
    await browserServer.kill();
  }
};

const { server, url } = await startServer(0);
let failed = 0;
const reproduced = new Map<string, boolean>();
try {
  console.log(`server ${url}, channel ${BROWSER_CHANNEL}, chromium profile ${DEFAULT_PROFILE}`);
  for (const run of RUNS) {
    const { result, pageErrors } = await runPage(url, run);
    console.log(`\n== ${run.scenario} [${run.wasm}] ${result.state}`);
    for (const e of result.entries) {
      const tag = e.kind === 'info' ? 'INFO' : e.ok ? 'PASS' : 'FAIL';
      if (tag === 'FAIL') failed += 1;
      console.log(`  ${tag} ${e.name}\n       ${compact(e.detail)}`);
    }
    if (run.expect === 'hazard') {
      const hit = result.value === true || (result.state === 'failed' && result.error?.startsWith('page lost') === true);
      reproduced.set(run.scenario, (reproduced.get(run.scenario) ?? false) || hit);
      console.log(`  HAZARD ${hit ? 'reproduced' : 'not reproduced this run'}${result.state === 'failed' ? ` (${result.error})` : ''}`);
    } else if (result.state === 'failed') { failed += 1; console.log(`  FAIL scenario threw: ${result.error}`); }
    if (pageErrors.length > 0) console.log(`  page errors: ${pageErrors.join(' | ')}`);
  }
  for (const [scenario, hit] of reproduced) {
    if (!hit) failed += 1;
    console.log(`\n${hit ? 'PASS' : 'FAIL'} negative control "${scenario}" reproduced its hazard in at least one run`);
  }
} finally {
  server.close();
}
console.log(failed === 0 ? '\nALL CHECKS PASSED' : `\n${failed} CHECK(S) FAILED`);
process.exit(failed === 0 ? 0 : 1);
