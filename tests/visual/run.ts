// Visual harness runner: renders each scene with a reference lib and a candidate lib, diffs, writes out/.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { chromium, type Browser, type Page } from '@playwright/test';
import { createServer } from 'vite';
import { CHROMIUM_PROFILES, DEFAULT_PROFILE, PATHS, type ChromiumProfile } from './config.ts';
import { diffPngs, SizeMismatchError } from './diff.ts';
import { writeReport, type Report, type SceneReport } from './report.ts';
import { SCENES, type Isolation, type SceneEntry } from './scenes.ts';
import type { HarnessState } from './page/main.ts';

type Lib = 'three' | 'locus3d';

/** Which libs are compared in each mode; selfcheck proves the harness itself is stable. */
const MODES = {
  selfcheck: { reference: 'three', candidate: 'three' },
  compare: { reference: 'three', candidate: 'locus3d' },
} as const satisfies Record<string, { reference: Lib; candidate: Lib }>;

/** Response headers per page isolation; one harness server per row (a scene's `isolation` picks it). */
const SERVER_HEADERS: Record<Isolation, Record<string, string>> = {
  isolated: { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' },
  none: {},
};

/**
 * Explicit time limits (ms) for one capture. Generous because ~56 scenes run back to back and the first request of a page makes Vite
 * transform modules; a limit only trips on a hung browser, not on a loaded machine.
 */
const TIMEOUTS = { navigation: 60_000, sceneReady: 60_000, canvas: 30_000, screenshot: 60_000 } as const;

/** How often a capture is attempted when the browser infrastructure (not the scene) fails. A pixel mismatch is never retried. */
const CAPTURE_ATTEMPTS = 3;

/**
 * `ok`: a screenshot. `scene-failed`: the page ran and reported the scene as failed (a real result, never retried).
 * `infra-failed`: Playwright or the page died before a result existed (navigation/ready/screenshot timeout, crashed page); retryable.
 */
type Capture =
  | { kind: 'ok'; png: Buffer }
  | { kind: 'scene-failed'; message: string }
  | { kind: 'infra-failed'; message: string };
/** A finished capture plus the infrastructure retries it needed. */
type Shot = Capture & { retries: string[] };

/** The page the run uses; replaced when a capture failed for infrastructure reasons so a crashed page cannot poison the next attempt. */
interface Session { browser: Browser; page: Page }

const captureOnce = async (page: Page, baseUrl: string, scene: SceneEntry, lib: Lib): Promise<Capture> => {
  const errors: string[] = [];
  const onError = (e: Error) => errors.push(e.message);
  page.on('pageerror', onError);
  try {
    await page.setViewportSize(scene.viewport);
    await page.goto(`${baseUrl}/?scene=${scene.name}&lib=${lib}`, { timeout: TIMEOUTS.navigation });
    await page.waitForFunction(() => (window as unknown as { __harness?: HarnessState }).__harness?.kind !== undefined && (window as unknown as { __harness: HarnessState }).__harness.kind !== 'pending', null, { timeout: TIMEOUTS.sceneReady });
    const state = await page.evaluate(() => (window as unknown as { __harness: HarnessState }).__harness);
    if (state.kind === 'failed') return { kind: 'scene-failed', message: `${lib} could not render "${scene.name}": ${state.message}` };
    const canvas = page.locator('canvas');
    await canvas.waitFor({ state: 'visible', timeout: TIMEOUTS.canvas });
    return { kind: 'ok', png: await canvas.screenshot({ timeout: TIMEOUTS.screenshot }) };
  } catch (e) {
    const detail = [e instanceof Error ? e.message.split('\n')[0] : String(e), ...errors].join('; ');
    return { kind: 'infra-failed', message: `${lib} page failed for "${scene.name}": ${detail}` };
  } finally {
    page.off('pageerror', onError);
  }
};

/** Captures with a bounded retry of infrastructure failures only; every retry is recorded in `retries` and printed in the report line. */
const renderScene = async (session: Session, baseUrl: string, scene: SceneEntry, lib: Lib): Promise<Shot> => {
  const retries: string[] = [];
  for (let attempt = 1; ; attempt++) {
    const shot = await captureOnce(session.page, baseUrl, scene, lib);
    if (shot.kind !== 'infra-failed' || attempt === CAPTURE_ATTEMPTS) return { ...shot, retries };
    retries.push(`${lib} attempt ${attempt}: ${shot.message}`);
    await session.page.close().catch(() => undefined);
    session.page = await session.browser.newPage();
  }
};

const runScene = async (session: Session, baseUrl: string, scene: SceneEntry, mode: keyof typeof MODES, outDir: string): Promise<SceneReport> => {
  const { reference, candidate } = MODES[mode];
  const refName = `${scene.name}.reference.${reference}.png`;
  const candName = `${scene.name}.candidate.${candidate}.png`;
  const diffName = `${scene.name}.diff.png`;
  const base: SceneReport = { name: scene.name, status: 'error', message: '', tolerance: scene.tolerance, diffPixels: null, diffRatio: null, files: { reference: null, candidate: null, diff: null }, retries: [] };

  const ref = await renderScene(session, baseUrl, scene, reference);
  const cand = await renderScene(session, baseUrl, scene, candidate);
  base.retries = [...ref.retries, ...cand.retries];
  if (ref.kind === 'ok') { writeFileSync(join(outDir, refName), ref.png); base.files.reference = refName; }
  if (cand.kind === 'ok') { writeFileSync(join(outDir, candName), cand.png); base.files.candidate = candName; }
  if (ref.kind !== 'ok' || cand.kind !== 'ok') {
    base.message = [ref, cand].flatMap((s) => (s.kind === 'ok' ? [] : [s.message])).join(' | ');
    return base;
  }
  try {
    const d = diffPngs(ref.png, cand.png, scene.tolerance.pixelThreshold);
    writeFileSync(join(outDir, diffName), d.diffPng);
    base.files.diff = diffName;
    base.diffPixels = d.diffPixels;
    base.diffRatio = d.diffRatio;
    const pass = d.diffRatio <= scene.tolerance.maxDiffRatio;
    base.status = pass ? 'pass' : 'fail';
    base.message = pass ? 'within tolerance' : `${d.diffPixels} pixels differ (ratio ${d.diffRatio.toFixed(5)} > ${scene.tolerance.maxDiffRatio})`;
  } catch (e) {
    if (!(e instanceof SizeMismatchError)) throw e;
    base.status = 'fail';
    base.message = e.message;
  }
  return base;
};

/** Selfcheck compares three with itself, so `expected` (about locus3d) does not apply there. */
const applyExpectation = (scene: SceneEntry, mode: keyof typeof MODES, r: SceneReport): SceneReport => {
  if (mode === 'selfcheck' || scene.expected === 'pass') return r;
  if (r.status === 'pass') return { ...r, status: 'unexpected-pass', message: `passes now; set expected: 'pass' for "${scene.name}" in tests/visual/scenes.ts` };
  return { ...r, status: 'pending', message: `pending (locus3d does not support this scene yet): ${r.message}` };
};

/** Statuses that make the run fail; `pending` is deliberately absent. */
const FATAL = new Set<SceneReport['status']>(['fail', 'error', 'unexpected-pass']);

const main = async (): Promise<number> => {
  const mode: keyof typeof MODES = process.argv.includes('--selfcheck') ? 'selfcheck' : 'compare';
  // Positional arguments select scenes by name (default: all).
  const only = process.argv.slice(2).filter((a) => !a.startsWith('--'));
  const selected = only.length === 0 ? SCENES : SCENES.filter((s) => only.includes(s.name));
  if (selected.length === 0) throw new Error(`no scene matches ${only.join(', ')}`);
  const profile = (process.env.LOCUS_CHROMIUM_PROFILE ?? DEFAULT_PROFILE) as ChromiumProfile;
  if (!(profile in CHROMIUM_PROFILES)) throw new Error(`unknown LOCUS_CHROMIUM_PROFILE "${profile}"`);

  rmSync(PATHS.out, { recursive: true, force: true });
  mkdirSync(PATHS.out, { recursive: true });

  const servers = await Promise.all((Object.keys(SERVER_HEADERS) as Isolation[]).map(async (isolation) => {
    const server = await createServer({ configFile: join(import.meta.dirname, 'vite.config.ts'), server: { headers: SERVER_HEADERS[isolation] } });
    await server.listen();
    const baseUrl = server.resolvedUrls?.local[0]?.replace(/\/$/, '');
    if (!baseUrl) throw new Error('vite did not report a local URL');
    return { isolation, server, baseUrl };
  }));
  const baseUrlOf = (isolation: Isolation) => servers.find((s) => s.isolation === isolation)!.baseUrl;
  const browser = await chromium.launch({ args: [...CHROMIUM_PROFILES[profile]] });
  const scenes: SceneReport[] = [];
  try {
    const session: Session = { browser, page: await browser.newPage() };
    for (const scene of selected) scenes.push(applyExpectation(scene, mode, await runScene(session, baseUrlOf(scene.isolation), scene, mode, PATHS.out)));
  } finally {
    await browser.close();
    await Promise.all(servers.map((s) => s.server.close()));
  }

  const report: Report = { mode, reference: MODES[mode].reference, candidate: MODES[mode].candidate, profile, scenes };
  writeReport(PATHS.out, report);
  for (const s of scenes) {
    console.log(`[${s.status.toUpperCase()}] ${s.name}: ${s.message}${s.retries.length ? ` (${s.retries.length} infrastructure retr${s.retries.length === 1 ? 'y' : 'ies'})` : ''}`);
    for (const r of s.retries) console.log(`  retried after: ${r}`);
  }
  const retried = scenes.filter((s) => s.retries.length > 0).length;
  console.log(`infrastructure retries: ${scenes.reduce((n, s) => n + s.retries.length, 0)} in ${retried} of ${scenes.length} scenes`);
  console.log(`report: ${join(PATHS.out, 'report.html')}`);
  return scenes.some((s) => FATAL.has(s.status)) ? 1 : 0;
};

process.exit(await main());
