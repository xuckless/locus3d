// Collector: runs on the machine that owns the browser. Serves the site, starts the driver, loads each check page in a fresh session and prints one JSON document of raw results (evaluation happens on the caller's side).
// Usage: node collect.ts --browser <id> --checks <id,id,...> --site <dir>   (stdout: last line `RESULT <json>`; progress goes to stderr)
import { spawn, type ChildProcess } from 'node:child_process';
import { createServer } from 'node:net';
import { mkdtempSync, rmSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { BROWSERS } from './browsers.ts';
import { CHECKS, type CheckSpec } from './checks.ts';
import { startSite, type Isolation } from './serve.ts';
import { driverFor, newSession, waitForDriver } from './webdriver.ts';

/** Raw outcome of one check page: explicit states, no flags. */
export type Collected =
  | { state: 'collected'; value: unknown; screenshotPng?: string; /** window.devicePixelRatio at capture: Safari's element screenshot is in device pixels. */ dpr?: number; ms: number; version: string }
  | { state: 'error'; message: string; ms: number; version: string };

const log = (m: string) => console.error(`[collect] ${m}`);
const expandHome = (p: string) => p.replace(/^~/, homedir());

const freePort = (): Promise<number> => new Promise((res) => {
  const s = createServer().listen(0, () => { const port = (s.address() as { port: number }).port; s.close(() => res(port)); });
});

const arg = (name: string): string => {
  const i = process.argv.indexOf(`--${name}`);
  if (i < 0 || !process.argv[i + 1]) throw new Error(`missing --${name}`);
  return process.argv[i + 1]!;
};

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Session deletions that never succeeded: an attached driver allows one session, so a leak must be loud. */
const leaked: string[] = [];

/** Deletes the session, bounded: a page hung in wasm can block the delete, so it is retried a few times before the leak is reported. */
const quitSession = async (d: ReturnType<typeof driverFor>, id: string): Promise<void> => {
  for (let attempt = 1; attempt <= 6; attempt++) {
    const done = await Promise.race([d.quit().then(() => true, () => false), sleep(10_000).then(() => false)]);
    if (done) return;
    log(`  session ${id}: delete attempt ${attempt} failed or timed out`);
  }
  leaked.push(id);
};

/** Loads one check page in a fresh session and reads its result. Always quits the session. */
const collectOne = async (driverUrl: string, caps: Record<string, unknown>, check: CheckSpec, origin: string): Promise<Collected> => {
  const t0 = Date.now();
  const session = await newSession(driverUrl, caps).catch((e: unknown) => { throw new Error(`session: ${e instanceof Error ? e.message : String(e)}`); });
  const d = driverFor(driverUrl, session);
  const version = String(session.capabilities.browserVersion ?? 'unknown');
  try {
    if (check.viewport) await d.setWindowRect(check.viewport.width, check.viewport.height);
    await d.navigate(`${origin}${check.page}`);
    for (;;) {
      if (await d.execute(`return Boolean(${check.doneExpr});`)) break;
      if (Date.now() - t0 > check.timeoutMs) throw new Error(`timed out after ${check.timeoutMs} ms waiting for the page result`);
      await sleep(250);
    }
    const value = await d.execute(check.readExpr);
    if (!check.screenshot) return { state: 'collected', value, ms: Date.now() - t0, version };
    await sleep(check.screenshot.settleMs);
    const dpr = Number(await d.execute('return window.devicePixelRatio;'));
    return { state: 'collected', value, screenshotPng: await d.elementScreenshot(check.screenshot.selector), dpr, ms: Date.now() - t0, version };
  } catch (e) {
    return { state: 'error', message: e instanceof Error ? e.message : String(e), ms: Date.now() - t0, version };
  } finally {
    await quitSession(d, session.id);
  }
};

const browser = BROWSERS.find((b) => b.id === arg('browser'));
if (!browser) throw new Error('unknown browser');
const wanted = arg('checks').split(',');
const checks = wanted.map((id) => CHECKS.find((c) => c.id === id) ?? (() => { throw new Error(`unknown check ${id}`); })());
const siteRoot = resolve(arg('site'));

const sites = new Map<Isolation, { origin: string; close: () => void }>();
for (const iso of ['isolated', 'none'] as const) {
  const { server, port } = await startSite(siteRoot, iso);
  sites.set(iso, { origin: `http://localhost:${port}`, close: () => server.close() });
}
const spawnSpec = browser.driver.kind === 'spawn' ? browser.driver : undefined;
const resolved = spawnSpec ? (expandHome(spawnSpec.command).startsWith('/') ? expandHome(spawnSpec.command) : join(siteRoot, expandHome(spawnSpec.command))) : '';

/** Attached driver: not ours to start or kill. Answers /status or the check is `blocked`; sessions are always deleted by collectOne. */
const collectAttached = async (check: CheckSpec, driverUrl: string): Promise<Collected> => {
  try {
    await waitForDriver(driverUrl, () => false, 5000);
    return await collectOne(driverUrl, browser.capabilities, check, sites.get(check.isolation)!.origin);
  } catch (e) {
    return { state: 'error', message: `driver: ${e instanceof Error ? e.message : String(e)}`, ms: 0, version: 'unknown' };
  }
};

/**
 * Runs one check against a fresh driver process, then kills the driver's whole process group by PID: a page stuck in
 * wasm (the hazard negative controls) can leave the driver and browser hanging, and nothing of ours may outlive the run.
 */
const collectWithDriver = async (check: CheckSpec): Promise<Collected> => {
  if (!spawnSpec) return collectAttached(check, (browser.driver as { url: string }).url);
  const port = await freePort();
  // Private TMPDIR: the driver's throwaway browser profile lands here, so a killed run leaves nothing behind in /tmp.
  const scratch = mkdtempSync(join(tmpdir(), 'locus3d-xb-'));
  const driver: ChildProcess = spawn(resolved, spawnSpec.args.map((a) => a.replace('{port}', String(port))), { stdio: ['ignore', 'pipe', 'pipe'], detached: true, env: { ...process.env, TMPDIR: scratch } });
  let exited = false;
  driver.on('exit', () => { exited = true; });
  let driverOutput = '';
  driver.stdout?.on('data', (d: Buffer) => { driverOutput += d; });
  driver.stderr?.on('data', (d: Buffer) => { driverOutput += d; });
  try {
    const driverUrl = `http://127.0.0.1:${port}`;
    await waitForDriver(driverUrl, () => exited).catch((e: unknown) => { throw new Error(`${e instanceof Error ? e.message : String(e)}; driver output: ${driverOutput.replace(/\s+/g, ' ').trim()}`); });
    return await collectOne(driverUrl, browser.capabilities, check, sites.get(check.isolation)!.origin);
  } catch (e) {
    return { state: 'error', message: `driver: ${e instanceof Error ? e.message : String(e)}`, ms: 0, version: 'unknown' };
  } finally {
    try { process.kill(-driver.pid!, 'SIGKILL'); } catch { /* already gone */ }
    await sleep(300); // let the killed browser release its files before removing them
    rmSync(scratch, { recursive: true, force: true });
  }
};

const results: Record<string, Collected> = {};
try {
  for (const check of checks) {
    log(`${browser.id}: ${check.id}`);
    results[check.id] = await collectWithDriver(check);
    log(`  -> ${results[check.id]!.state}`);
  }
} finally {
  for (const s of sites.values()) s.close();
}
if (leaked.length > 0) console.error(`[collect] LEAKED SESSIONS (delete by hand): ${leaked.join(', ')}`);
console.log(`RESULT ${JSON.stringify(results)}`);
process.exit(0);
