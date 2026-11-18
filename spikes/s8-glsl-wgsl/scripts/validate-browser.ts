// Validates every translated WGSL module in headless Chromium (real WebGPU): createShaderModule + getCompilationInfo,
// then createRenderPipeline (layout:'auto') on the vertex+fragment pair, which also checks interstage matching.
import { chromium } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createServer } from 'node:http';
import { CHROMIUM_PROFILES } from '../../../tests/visual/config.ts';

const here = resolve(import.meta.dirname, '..');
const cand = process.argv[2] ?? 'naga';
const path = resolve(here, 'out', cand, 'results.json');
const rows: any[] = JSON.parse(readFileSync(path, 'utf8'));
const browser = await chromium.launch({ args: [...CHROMIUM_PROFILES.swiftshader] });
const page = await browser.newPage();
await page.addInitScript('window.__name = (f) => f;'); // tsx/esbuild keepNames helper used inside evaluate()
// WebGPU needs a secure context: serve an empty page from localhost.
const server = createServer((_q, res) => { res.setHeader('content-type', 'text/html'); res.end('<!doctype html><title>s8</title>'); });
await new Promise<void>((r) => server.listen(0, r));
await page.goto(`http://localhost:${(server.address() as any).port}/`);
const info = await page.evaluate(async () => {
  const a = await (navigator as any).gpu?.requestAdapter();
  return a ? { arch: a.info?.architecture, vendor: a.info?.vendor, fallback: a.isFallbackAdapter, ua: navigator.userAgent } : null;
});
if (!info) throw new Error('no WebGPU adapter');
console.log('adapter', JSON.stringify(info));

const verdicts = await page.evaluate(async (rows) => {
  const gpu = (navigator as any).gpu;
  const adapter = await gpu.requestAdapter();
  const device = await adapter.requestDevice();
  const fmtOf = (ty: any): string | null => {
    const pre = ty.k === 'Float' ? 'float32' : ty.k === 'Sint' ? 'sint32' : ty.k === 'Uint' ? 'uint32' : null;
    if (!pre) return null;
    return ty.t === 'scalar' ? pre : ty.t === 'vec' ? `${pre}x${ty.n}` : null;
  };
  const out: Record<string, any> = {};
  for (const r of rows) {
    if (!r.wgsl?.vertex) continue;
    const v: any = { modules: {} };
    const mods: any = {};
    for (const st of ['vertex', 'fragment']) {
      device.pushErrorScope('validation');
      const m = device.createShaderModule({ code: r.wgsl[st] });
      const ci = await m.getCompilationInfo();
      const err = await device.popErrorScope();
      mods[st] = m;
      const errs = ci.messages.filter((x: any) => x.type === 'error').map((x: any) => `${x.lineNum}:${x.linePos} ${x.message}`);
      const warns = ci.messages.filter((x: any) => x.type !== 'error').map((x: any) => `${x.lineNum}:${x.linePos} ${x.message}`);
      v.modules[st] = { ok: errs.length === 0 && !err, errors: errs, warnings: warns, scopeError: err?.message ?? null };
    }
    if (v.modules.vertex.ok && v.modules.fragment.ok && r.io) {
      const buffers: any[] = []; let bad = '';
      for (const i of r.io.vertex.inputs) {
        if (typeof i.binding !== 'number') continue;
        const f = fmtOf(i.ty);
        if (!f) { bad = `attribute ${i.name} type ${JSON.stringify(i.ty)}`; continue; }
        buffers.push({ arrayStride: 64, attributes: [{ shaderLocation: i.binding, offset: 0, format: f }] });
      }
      const targets: any[] = [];
      let depth = false;
      for (const o of r.io.fragment.outputs) {
        if (typeof o.binding === 'number') targets[o.binding] = { format: 'rgba16float' };
        else if (o.binding === 'FragDepth') depth = true;
      }
      for (let i = 0; i < targets.length; i++) targets[i] ??= null;
      device.pushErrorScope('validation');
      const desc: any = {
        layout: 'auto',
        vertex: { module: mods.vertex, entryPoint: 'main', buffers },
        fragment: { module: mods.fragment, entryPoint: 'main', targets },
        primitive: { topology: 'triangle-list' },
      };
      if (depth) desc.depthStencil = { format: 'depth32float', depthWriteEnabled: true, depthCompare: 'less' };
      let perr: any = null;
      try { device.createRenderPipeline(desc); } catch (e: any) { perr = String(e.message); }
      const err = await device.popErrorScope();
      v.pipeline = { ok: !perr && !err, error: perr ?? err?.message ?? bad ?? null };
    }
    out[r.id] = v;
  }
  return out;
}, rows);

for (const r of rows) r.browser = verdicts[r.id] ?? null;
writeFileSync(path, JSON.stringify(rows));
writeFileSync(resolve(here, 'out', cand, 'browser-verdicts.json'), JSON.stringify({ adapter: info, verdicts }, null, 1));
for (const r of rows) {
  const v = r.browser;
  console.log(r.id.padEnd(34), v ? `module v:${v.modules.vertex.ok ? 'OK' : 'BAD'} f:${v.modules.fragment.ok ? 'OK' : 'BAD'} pipeline:${v.pipeline ? (v.pipeline.ok ? 'OK' : 'BAD') : '-'}` : '(not translated)',
    v ? [...v.modules.vertex.errors, ...v.modules.fragment.errors, v.pipeline && !v.pipeline.ok ? 'PIPE: ' + v.pipeline.error : ''].filter(Boolean).join(' | ').slice(0, 400) : '');
}
await browser.close();
server.close();
