// Translates every corpus entry with the naga candidate, writes WGSL + results.json to out/, and measures time per shader.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { loadNaga } from '../glue/naga-wasm.ts';
import { translatePair } from '../glue/translate.ts';

const here = resolve(import.meta.dirname, '..');
const wasmPath = process.argv[2] ?? resolve(here, 'target/wasm32-unknown-unknown/release/naga_glue.wasm');
const outDir = resolve(here, 'out', process.argv[3] ?? 'naga');
mkdirSync(resolve(outDir, 'wgsl'), { recursive: true });
const naga = await loadNaga(readFileSync(wasmPath));
const manifest: any[] = JSON.parse(readFileSync(resolve(here, 'corpus/manifest.json'), 'utf8'));
const results: any[] = [];
const median = (a: number[]) => a.slice().sort((x, y) => x - y)[a.length >> 1];
for (const c of manifest) {
  const vs = readFileSync(resolve(here, 'corpus', c.vs), 'utf8');
  const fs = readFileSync(resolve(here, 'corpus', c.fs), 'utf8');
  const r = translatePair(naga, vs, fs);
  if (!r.ok && r.debug) (c as any).debug = r.debug;
  const times: number[] = [];
  const cold = r.timings;
  for (let i = 0; i < 15; i++) { const t = translatePair(naga, vs, fs).timings; times.push(t.preprocess + t.rewrite + t.naga); }
  const row: any = { id: c.id, group: c.group, ok: r.ok, errors: r.errors, expectError: c.expectError ?? null, coldMs: cold.preprocess + cold.rewrite + cold.naga, medianMs: median(times), inputBytes: vs.length + fs.length };
  if (r.ok) {
    for (const st of ['vertex', 'fragment'] as const) writeFileSync(resolve(outDir, 'wgsl', `${c.id.replace('/', '__')}.${st}.wgsl`), r[st]!.wgsl);
    row.vk = { vertex: r.debug!.vertex, fragment: r.debug!.fragment };
    row.wgsl = { vertex: r.vertex!.wgsl, fragment: r.fragment!.wgsl };
    row.uniforms = r.uniforms; row.samplers = r.samplers; row.io = { vertex: r.vertex!.io, fragment: r.fragment!.io };
  }
  results.push(row);
  console.log(c.id.padEnd(34), r.ok ? 'OK  ' : 'FAIL', row.medianMs.toFixed(1).padStart(6), 'ms', r.errors.map((e) => `${e.stage}:${e.line}:${e.phase}: ${e.msg}`).join(' | ').slice(0, 220));
}
writeFileSync(resolve(outDir, 'results.json'), JSON.stringify(results));
