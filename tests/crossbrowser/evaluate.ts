// Turns each check's raw collected result into verdict rows (pass / fail / unsupported / blocked) with a message. Runs on the caller's machine only.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import pixelmatch from 'pixelmatch';
import { PNG } from 'pngjs';
import { SCENES } from '../visual/scenes.ts';
import type { Collected } from './collect.ts';
import type { BootFailure, BootResult } from '../runtime/page/boot.ts';
import type { FrameCommitResult } from '../runtime/page/frame-commit.ts';
import { bootFailureProblems, bootProblems, protocolProblems, tearingControlProblems } from '../runtime/verdicts.ts';

/** `unsupported`: the browser lacks the feature (a fact, not a bug). `blocked`: the check could not run (driver/session problem). */
export type Status = 'pass' | 'fail' | 'unsupported' | 'blocked';
export interface Row { name: string; status: Status; detail: string }

type Ok = Extract<Collected, { state: 'collected' }>;
/** `all`: every raw result of the same browser, for checks that compare against another check's capture. */
type Evaluator = (value: unknown, collected: Ok, all: Record<string, Collected>, checkId: string) => Row[];

const short = (v: unknown) => { const s = JSON.stringify(v); return s.length > 300 ? `${s.slice(0, 300)}...` : s; };

type ProbeResult = { probes: Record<string, Record<string, unknown>> };

/** Probe table: probe key -> how its value maps to a verdict. */
const PROBE_VERDICT: Record<string, (v: Record<string, unknown>) => { status: Status; detail: string }> = {
  crossOriginIsolated: (v) => (v.value === true ? { status: 'pass', detail: 'true' } : { status: 'unsupported', detail: 'false' }),
  secureContext: (v) => (v.value === true ? { status: 'pass', detail: 'true' } : { status: 'fail', detail: 'false' }),
  sharedWasmMemory: (v) => (v.ok ? { status: 'pass', detail: `largest maximum ${v.largestMaximumPages} pages (${Number(v.largestMaximumPages) / 16} MiB)` } : { status: 'unsupported', detail: short(v.attempts) }),
  memoryToResizableBuffer: (v) => (v.present ? { status: v.resizable ? 'pass' : 'fail', detail: short(v) } : { status: 'unsupported', detail: 'Memory.prototype.toResizableBuffer missing' }),
  // Without isolation a shared memory can be built but not sent to a worker: that is the documented unsupported case.
  'worker.sharedMemoryPostMessage': (v) => (typeof v.error === 'string' && v.error.startsWith('DataCloneError') ? { status: 'unsupported', detail: v.error } : genericVerdict(v)),
  'main.requestAdapter': (v) => adapterVerdict(v),
  'worker.requestAdapter': (v) => adapterVerdict(v),
};

const adapterVerdict = (v: Record<string, unknown>): { status: Status; detail: string } => {
  if (v.present === false) return { status: 'unsupported', detail: 'navigator.gpu missing' };
  if (v.adapter === null) return { status: 'unsupported', detail: 'requestAdapter() resolved null' };
  const a = v.adapter as Record<string, unknown>;
  const device = v.device as { ok?: boolean } | undefined;
  return { status: device?.ok ? 'pass' : 'fail', detail: `adapter ${short(a)} format=${v.preferredCanvasFormat} device ok` };
};

const genericVerdict = (v: Record<string, unknown>): { status: Status; detail: string } => {
  if (typeof v.error === 'string') return { status: 'fail', detail: v.error };
  if (v.present === true || v.ok === true) return { status: 'pass', detail: short(v) };
  return { status: 'unsupported', detail: String(v.reason ?? short(v)) };
};

const probe: Evaluator = (value) => {
  const { probes } = value as ProbeResult;
  // A GPU API that cannot exist when navigator.gpu is missing is unsupported, not a failure of the probe.
  const noGpu = (name: string) => probes[`${name.split('.')[0]}.navigator.gpu`]?.present === false;
  const ua = { name: 'userAgent', status: 'pass' as const, detail: String((value as { userAgent: string }).userAgent) };
  return [ua, ...Object.entries(probes).map(([name, v]) => {
    const verdict = typeof v.error === 'string' && name.endsWith('webgpuOffscreenContext') && noGpu(name)
      ? { status: 'unsupported' as const, detail: 'navigator.gpu missing' }
      : PROBE_VERDICT[name]?.(v) ?? genericVerdict(v);
    return { name, ...verdict };
  })];
};

/** Box-averages an integer-scaled capture back to CSS pixels: Safari's element screenshot is in device pixels (Retina: 2x), Firefox's is in CSS pixels. Only applied when the width is exactly `cssWidth * dpr`. */
const toCssPixels = (png: PNG, cssWidth: number, dpr: number | undefined): PNG => {
  const f = Math.round(dpr ?? 1);
  if (f <= 1 || png.width !== cssWidth * f) return png;
  const out = new PNG({ width: png.width / f, height: png.height / f });
  for (let y = 0; y < out.height; y++) for (let x = 0; x < out.width; x++) for (let ch = 0; ch < 4; ch++) {
    let sum = 0;
    for (let dy = 0; dy < f; dy++) for (let dx = 0; dx < f; dx++) sum += png.data[((y * f + dy) * png.width + x * f + dx) * 4 + ch]!;
    out.data[(y * out.width + x) * 4 + ch] = Math.round(sum / (f * f));
  }
  return out;
};

const TRIANGLE = [255, 128, 0], CLEAR = [26, 51, 102], TOL = 3;

const px = (png: PNG, x: number, y: number): number[] => { const i = (png.width * y + x) * 4; return [png.data[i]!, png.data[i + 1]!, png.data[i + 2]!]; };
const near = (a: number[], b: number[]) => a.every((c, i) => Math.abs(c - b[i]!) <= TOL);

const s1: Evaluator = (value, c) => {
  if (value !== 'started') return [{ name: 's1', status: 'fail', detail: `worker status ${short(value)}` }];
  if (!c.screenshotPng) return [{ name: 's1', status: 'fail', detail: 'no screenshot' }];
  const png = toCssPixels(PNG.sync.read(Buffer.from(c.screenshotPng, 'base64')), 256, c.dpr);
  const [center, corner, far] = [px(png, 128, 128), px(png, 3, 3), px(png, 250, 250)];
  const ok = png.width === 256 && png.height === 256 && near(center, TRIANGLE) && near(corner, CLEAR) && near(far, CLEAR);
  return [{ name: 's1', status: ok ? 'pass' : 'fail', detail: `element screenshot ${png.width}x${png.height} center=${center} corner=${corner} bottom-right=${far} (want ${TRIANGLE} / ${CLEAR})` }];
};

type SpikeResult = { state: string; scenario: string; error?: string; value?: unknown; entries: { kind: string; name: string; ok: boolean; detail: unknown }[] };

const reproduced = (c: Collected | undefined) => c !== undefined && (c.state === 'error' ? /timed out|aborted due to timeout/.test(c.message) : (c.value as SpikeResult).value === true);

const s2 = (hazard: boolean): Evaluator => (value, _c, all, id) => {
  const r = value as SpikeResult;
  const failed = r.entries.filter((e) => e.kind === 'check' && !e.ok).map((e) => e.name);
  const checks = r.entries.filter((e) => e.kind === 'check').length;
  if (hazard) {
    // Whether a given race hits is timing-dependent: the control works if either build variant reproduces it (as spikes/s2 check.ts).
    const hit = r.value === true;
    const sibling = ['debug', 'speed'].some((w) => reproduced(all[`s2:${r.scenario}:${w}`]));
    return [{ name: r.scenario, status: hit || sibling ? 'pass' : 'fail', detail: hit ? 'hazard reproduced (negative control works)' : sibling ? 'not reproduced in this variant, reproduced in the other (timing-dependent)' : `hazard not reproduced in either variant (state=${r.state})` }];
  }
  if (r.state === 'failed') return [{ name: r.scenario, status: 'fail', detail: `scenario threw: ${r.error?.split('\n').slice(0, 3).join(' | ')}; ${checks - failed.length}/${checks} checks passed before` }];
  return [{ name: r.scenario, status: failed.length === 0 ? 'pass' : 'fail', detail: failed.length === 0 ? `${checks} checks passed` : `failed: ${failed.join('; ')}` }];
};


type Page<T> = { state: string; value?: T; message?: string };

/** Verdict from a runtime test page result; the conditions are the shared ones of tests/runtime/verdicts.ts (also used by tests/runtime/run.ts). */
const runtimeTest: Evaluator = (value, _c, _all, id) => {
  const r = value as Page<unknown>;
  if (r.state !== 'done' || !r.value) return [{ name: id, status: 'fail', detail: r.message ?? `page state ${r.state}` }];
  const v = r.value;
  let bad: string[];
  if (id.startsWith('rt:boot-failure:')) {
    // Only meaningful where WebGPU is missing: init() must reject with a message instead of hanging.
    if ((v as BootFailure).rejected === false) return [{ name: id, status: 'unsupported', detail: 'engine started (this browser has WebGPU); test needs a browser without it' }];
    bad = bootFailureProblems(v as BootFailure);
  } else if (id.startsWith('rt:boot:')) bad = bootProblems(id.slice(8), v as BootResult);
  else if (id === 'rt:frame-commit:protocol') bad = protocolProblems(v as FrameCommitResult);
  else bad = tearingControlProblems(v as FrameCommitResult);
  return [{ name: id, status: bad.length === 0 ? 'pass' : 'fail', detail: bad.length === 0 ? short(v) : bad.join('; ') }];
};

const decodeShot = (c: Collected | undefined, cssWidth: number) => (c?.state === 'collected' && c.screenshotPng ? toCssPixels(PNG.sync.read(Buffer.from(c.screenshotPng, 'base64')), cssWidth, c.dpr) : null);

const diffRatio = (a: PNG, b: PNG, threshold: number): number | string => {
  if (a.width !== b.width || a.height !== b.height) return `size ${a.width}x${a.height} vs ${b.width}x${b.height}`;
  return pixelmatch(a.data, b.data, undefined, a.width, a.height, { threshold }) / (a.width * a.height);
};

const CHROMIUM_REFERENCE_DIR = join(import.meta.dirname, '../visual/out');

/** Visual scene: the page must reach `ready`; the locus3d capture is then diffed against three.js in the same browser and against the Chromium reference image if present. */
const visual: Evaluator = (value, c, all, id) => {
  const state = value as { kind: string; message?: string };
  if (state.kind !== 'ready') return [{ name: id, status: 'fail', detail: state.message ?? `harness state ${state.kind}` }];
  const [, scene, lib] = id.split(':');
  const entry = SCENES.find((s) => s.name === scene)!;
  const shot = decodeShot(c, entry.viewport.width);
  if (!shot) return [{ name: id, status: 'fail', detail: 'no screenshot' }];
  if (lib === 'three') return [{ name: id, status: 'pass', detail: `rendered ${shot.width}x${shot.height}` }];
  const tol = entry.tolerance;
  if (shot.width !== entry.viewport.width || shot.height !== entry.viewport.height) return [{ name: id, status: 'fail', detail: `screenshot ${shot.width}x${shot.height}, scene viewport ${entry.viewport.width}x${entry.viewport.height} (canvas clipped by the window?)` }];
  const rows: Row[] = [];
  const ref = decodeShot(all[`visual:${scene}:three`], entry.viewport.width);
  const same = ref ? diffRatio(shot, ref, tol.pixelThreshold) : 'three.js capture missing';
  rows.push({ name: id, status: typeof same === 'number' && same <= tol.maxDiffRatio ? 'pass' : 'fail', detail: `vs three.js in this browser: ${typeof same === 'number' ? `${(same * 100).toFixed(3)}% pixels differ (max ${tol.maxDiffRatio * 100}%)` : same}` });
  const refPath = join(CHROMIUM_REFERENCE_DIR, `${scene}.reference.three.png`);
  if (existsSync(refPath)) {
    const chromium = diffRatio(shot, PNG.sync.read(readFileSync(refPath)), tol.pixelThreshold);
    rows.push({ name: `${id} (vs Chromium reference)`, status: typeof chromium === 'number' && chromium <= tol.maxDiffRatio ? 'pass' : 'fail', detail: typeof chromium === 'number' ? `${(chromium * 100).toFixed(3)}% pixels differ` : chromium });
  }
  return rows;
};

/** Negative controls (spike hazards): reproducing the hazard is the passing outcome. */
const HAZARD_PREFIXES = ['s2:alloc', 's2:sharedstack'];

/** check id prefix -> evaluator. First matching prefix wins. */
const EVALUATORS: readonly (readonly [string, Evaluator])[] = [
  ['probe:', probe],
  ['s1', s1],
  ['rt:', runtimeTest],
  ['visual:', visual],
  ['s2:alloc', s2(true)],
  ['s2:sharedstack', s2(true)],
  ['s2:', s2(false)],
];

/** Verdict rows for one check; a collector error becomes a single `blocked` or `fail` row carrying the message. */
export const evaluate = (checkId: string, collected: Collected, all: Record<string, Collected>): Row[] => {
  // A negative control that hangs the page (a livelock in wasm) has reproduced its hazard, as in the Chromium spike run.
  if (collected.state === 'error' && HAZARD_PREFIXES.some((p) => checkId.startsWith(p)) && reproduced(collected)) {
    return [{ name: checkId, status: 'pass', detail: `hazard reproduced as a page hang (${collected.message})` }];
  }
  if (collected.state === 'error') return [{ name: checkId, status: /^(driver|session):/.test(collected.message) ? 'blocked' : 'fail', detail: collected.message }];
  const evaluator = EVALUATORS.find(([prefix]) => checkId.startsWith(prefix))?.[1];
  if (!evaluator) throw new Error(`no evaluator for check ${checkId}`);
  const probeKind = checkId.startsWith('probe:') ? checkId.slice(6) : null;
  return evaluator(collected.value, collected, all, checkId).map((r) => ({ ...r, name: probeKind ? `${probeKind}/${r.name}` : r.name === checkId || r.name.startsWith(`${checkId} `) ? r.name : checkId }));
};
