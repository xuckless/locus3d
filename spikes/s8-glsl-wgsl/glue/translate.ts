// Orchestrates preprocess -> rewrite -> naga for a vertex+fragment pair and assembles the reflection the engine needs.
import type { NagaWasm } from './naga-wasm.ts';
import { buildPlan, emitStage, parseStage, type Tok } from './es300-to-vulkan.ts';

export interface TranslateError { stage: 'vertex' | 'fragment' | 'link'; phase: string; line: number; col: number; msg: string }
export interface Translated {
  ok: boolean;
  vertex?: { wgsl: string; vulkanGlsl: string; io: any; globals: any[] };
  fragment?: { wgsl: string; vulkanGlsl: string; io: any; globals: any[] };
  uniforms?: { name: string; type: string; arrayLen: number | null; offset?: number; usedIn: string[]; note?: string }[];
  samplers?: any[];
  errors: TranslateError[];
  debug?: { vertex: string; fragment: string };
  timings: { preprocess: number; rewrite: number; naga: number };
}

// GLSL permits implicit-LOD sampling and derivatives in non-uniform control flow (undefined result); WGSL rejects it unless this diagnostic is off.
const DIAG_OFF = 'diagnostic(off, derivative_uniformity);\n';

export function translatePair(naga: NagaWasm, vsSrc: string, fsSrc: string, attrLoc: Record<string, number> = {}): Translated {
  const R: Translated = { ok: false, errors: [], timings: { preprocess: 0, rewrite: 0, naga: 0 } };
  const now = () => performance.now();
  let t0 = now();
  const pp = { vertex: naga.preprocess(vsSrc), fragment: naga.preprocess(fsSrc) };
  R.timings.preprocess = now() - t0;
  for (const st of ['vertex', 'fragment'] as const) {
    const r = pp[st];
    if (!r.ok) R.errors.push({ stage: st, phase: 'preprocess', line: r.line, col: 0, msg: r.error });
  }
  if (R.errors.length) return R;
  t0 = now();
  const vs = parseStage('vertex', (pp.vertex as any).tokens as Tok[]);
  const fs = parseStage('fragment', (pp.fragment as any).tokens as Tok[]);
  const { plan, errors: linkErrs } = buildPlan(vs, fs);
  for (const e of linkErrs) R.errors.push({ stage: 'link', phase: 'link', line: 0, col: 0, msg: e });
  const ev = emitStage(vs, plan, attrLoc);
  const ef = emitStage(fs, plan, {});
  R.timings.rewrite = now() - t0;
  R.debug = { vertex: ev.text, fragment: ef.text };
  if (R.errors.length) return R;
  t0 = now();
  const res: any = {};
  for (const [st, e] of [['vertex', ev], ['fragment', ef]] as const) {
    const r = naga.translate(e.text, st);
    if (!r.ok) {
      for (const er of r.errors) R.errors.push({ stage: st, phase: r.stage, line: e.lineMap[er.line] ?? er.line, col: er.col, msg: er.msg });
    } else res[st] = { wgsl: DIAG_OFF + r.wgsl, vulkanGlsl: e.text, io: r.io, globals: r.globals };
  }
  R.timings.naga = now() - t0;
  if (R.errors.length) return R;
  const ublock = res.vertex.globals.find((g: any) => g.space === 'Uniform' && g.binding?.group === 0) ?? res.fragment.globals.find((g: any) => g.space === 'Uniform' && g.binding?.group === 0);
  const members: any[] = ublock?.ty.members ?? [];
  R.uniforms = plan.uniforms.map((u) => {
    const m = members.find((x) => x.name === u.name);
    const usedIn = [ev.used.has(u.name) ? 'vertex' : '', ef.used.has(u.name) ? 'fragment' : ''].filter(Boolean);
    return { name: u.name, type: u.type, arrayLen: u.arrayLen, offset: m?.offset, usedIn, note: u.asInt ? 'bool stored as i32' : u.padded ? 'array padded to vec4 elements' : undefined };
  });
  R.samplers = plan.samplers;
  R.vertex = res.vertex; R.fragment = res.fragment; R.ok = true;
  return R;
}
